//! The racers' levels of detail (item 160, S13's group C,
//! `tools/research-push/S13_LOOKS_SOUNDS.md` 3.2): which solid a racer
//! draws for each part at levels B, C and D, from the original's table and
//! gates.
//!
//! - **The table**, `0x634800` (the render build): for each configuration
//!   slot 0 to 62 but 35 to 46 (the trunk audio's components,
//!   `0x6348BF..0x6348C4`), each model row (0 primary, 1 secondary) and each
//!   level 0 to 3, a row that names a model there has it made by its name's
//!   hash (`car_parts_db::PartsDatabase::owner_lod_hash`) into `render
//!   +0x17A8 + 0x20 slot + 0x10 row + 4 level`. A named level the geometry
//!   lacks takes the level above's entry (`0x634A8A..0x634AB9`: the model
//!   bound to no solid, `+0xC` 0, is freed, and level 0 left empty); a level
//!   the row does not name stays empty. The car's box grows from level A's
//!   models only (`0x634E9A..0x634EC6`), so nothing here moves it.
//! - **The main loop's gate**, `0x623080..0x62344B`: a row draws at a level
//!   only with its A entry and that level's entry both made (`0x6230A2`,
//!   `0x6230B6`), and only where the slot's own rule admits it
//!   (`n41_parts_spec.json`, 1,512 `racer_slot_lod_gate` fixtures):
//!   [`SLOT_ROWS`] for a closed car, a wide body's doors not at D.
//! - **The exhaust pass**, `0x6244D5..0x624C95`: at every exhaust marker
//!   (`config +0x598`) the exhaust's two rows (slot 16, `+0x19A8` and
//!   `+0x19B8`, `0x624BE0`) at their **A** entries whatever the level, at
//!   level 1 or nearer (`0x6244D5`; past it only with the draw's flag
//!   `[ebp+0x2c]`, which the race's call `0x6316D0` passes 0, `0x63185C`):
//!   [`EXHAUST`], [`exhaust_drawn`]. The plate pass after it (slot 33,
//!   `+0x1BC8`, `0x6253A9`) takes its A the same way, not at D
//!   (`0x624C9B`); the port draws no plate.
//! - **The specialty pass**, `0x625A76..0x62700E`: the roof (slot 7,
//!   `+0x1888`), the spoiler (12, `+0x1928`) and the wing mirrors (32,
//!   `+0x1BA8`), both rows each, at the body's level from the same table,
//!   and not at D (`0x625A76`); no A test.
//!
//! The port's level A is `car_body::select`'s, which stays as it is: on the
//! RX8, Celica, IS300, Impreza and Corolla its body is the door-filling
//! level, not A (`gizmo_nfs::select_car`). [`Families`] is the reverse
//! index that finds each chosen solid's row by hash (the geometry clips a
//! long name before its level's letter, 3 to 15 a car, N41), and
//! [`Families::level_of`] takes the row's solid at a level by the table's
//! rule and gate; [`Families::entry`] is the table's entry alone, for the
//! slots drawn by passes of their own at their own levels (the wheels, the
//! brakes), and the exhaust's A, `entry` at 0, at B or nearer
//! ([`exhaust_drawn`]): its rows name only an A, so its entry at B is
//! empty. Ours: a level above the chosen solid's own keeps the chosen
//! solid (the door-filling body keeps its doors), and the chosen solid
//! stands for the A entry the main loop tests; a solid no row names keeps
//! the name route, `_A` to `_B`, falling back as the table does, and is
//! counted (none on any player car, `racerlight --levels`).

use std::collections::{HashMap, HashSet};

use crate::car_parts_db::{OwnerTable, PartsDatabase};
use crate::car_rating::DB_SLOT;

/// The configuration slots the table has (`0x634800`'s loop).
pub const SLOTS: usize = 63;
/// A, B, C and D.
pub const LEVELS: usize = 4;
/// The level the specialty pass and the bumpers stop at (`0x625A76`).
pub const D: usize = 3;

/// The rows the main loop draws for a closed car, by slot and level, a bit
/// a row (1 the primary, 2 the secondary): `0x623080..0x62344B`, the
/// closed `racer_slot_lod_gate` fixtures. The base (0), body (5), wide
/// body (6), top's primary (8), lamps (14, 15), doors (17, 18), fender
/// (23), quarter (24), damage (47 to 51) and decals (52 to 62) at every
/// level; the bumpers (1, 2), trunk (10) and skirt (11) not at D; the hood
/// (9) both rows at A, the primary at B and C, none at D. The mirrors (3,
/// 4, 32), roof (7), spoiler (12), engine (13), exhaust (16), brakes,
/// wheels, spinner, plate and trunk audio (27 to 46) are other passes'; the
/// panels, sills and undersides (19 to 22, 25, 26) only a door, hood or
/// trunk open, which a racer never is. The top's row is the primary on a
/// closed car; a convertible with a roof part above level 0 takes the
/// secondary instead (the car type's predicate `0x60C850`), which the
/// port's selection does not build.
pub const SLOT_ROWS: [[u8; LEVELS]; SLOTS] = {
    let mut rows = [[0u8; LEVELS]; SLOTS];
    let every = [3, 3, 3, 3];
    let not_d = [3, 3, 3, 0];
    rows[0] = every;
    rows[1] = not_d;
    rows[2] = not_d;
    rows[5] = every;
    rows[6] = every;
    rows[8] = [1, 1, 1, 1];
    rows[9] = [3, 1, 1, 0];
    rows[10] = not_d;
    rows[11] = not_d;
    rows[14] = every;
    rows[15] = every;
    rows[17] = every;
    rows[18] = every;
    rows[23] = every;
    rows[24] = every;
    let mut slot = 47;
    while slot < SLOTS {
        rows[slot] = every;
        slot += 1;
    }
    rows
};

/// The slots the specialty pass draws from the table (`0x625A76..0x62700E`):
/// the roof, the spoiler and the wing mirrors.
pub const SPECIALTY: [usize; 3] = [7, 12, 32];

/// The exhaust's slot, which the main loop skips (the jump table
/// `0x630D2C`): its own pass's, `0x6244D5..0x624C95`.
pub const EXHAUST: usize = 16;
/// The level the exhaust pass stops at (`0x6244D5`: `cmp level, 1; jle`).
pub const EXHAUST_UP_TO: usize = 1;

/// Whether the exhaust pass draws at `level`: B or nearer (`0x6244D5`; the
/// draw's flag that takes it further, `[ebp+0x2c]`, is 0 in the race's
/// call, `0x63185C`). At either level it draws the exhaust rows' A entries
/// (`+0x19A8`, `+0x19B8`, `0x624BE0`), so the solid is the chosen exhaust
/// itself ([`Families::entry`] at 0), never the level's entry, which is
/// empty: the exhaust's rows name only an A (`<CAR>_KIT00_EXHAUST_A` and
/// the ten shared tips; the Hummer holds none).
pub fn exhaust_drawn(level: usize) -> bool {
    level <= EXHAUST_UP_TO
}

/// The farthest body level the wheel pass runs at (`0x6274BA..0x627515`:
/// `cmp [esp+0x6c], 2; jg 0x62DF66`, N17): at D a racer draws no wheel,
/// spinner or brake. Its `BODY_D` is a shell of the whole car down to the
/// tyres (the 240SX's from z -0.21 m, its wheels' bottom -0.19).
pub const WHEELS_UP_TO: usize = 2;

/// The level the wheel pass takes the rims' rows at (slot 29 `+0x1B48`,
/// `+0x1B58`; slot 30 `+0x1B68`, `+0x1B78`): the companion's, held to C
/// (`0x627640..0x627653`). The port's companion is the body's.
pub fn wheel_level(level: usize) -> usize {
    level.min(2)
}

/// Whether the wheel pass runs at a body level ([`WHEELS_UP_TO`]).
pub fn wheels_drawn(level: usize) -> bool {
    level <= WHEELS_UP_TO
}

/// The farthest body level the brakes are drawn at (`0x62DF66`: `cmp
/// [esp+0x6c], 1; jg`, N17; `racer_look::BRAKES_UP_TO`).
pub const BRAKES_UP_TO: usize = 1;

/// The level the brakes' rows (`+0x1B08`, `+0x1B18`) are taken at in a
/// race: `0x62DFFD..0x62E03C` reads 0 in game state 3 (the front end) and
/// 1 in every other (`[esp+0x188]`, N17's "brake detail"), whatever the
/// body's level, and the pass runs at body level 1 or nearer (`0x62DF66`).
/// A fitted brake (its part's level bits, `0x62E020`) takes the front row
/// at the rear too.
pub const RACE_BRAKE_LEVEL: usize = 1;

/// Whether `0x634800` fills a slot: not the trunk audio's components.
pub fn filled(slot: usize) -> bool {
    slot < SLOTS && !(35..=46).contains(&slot)
}

/// Whether a level draws a slot's row: the main loop's gate, a wide body's
/// doors not at D (`0x623080`'s slots 17 and 18 with `+0xD8`, the fitted
/// wide body's level above 0), or the specialty pass's.
pub fn drawn(slot: usize, row: usize, level: usize, wide: bool) -> bool {
    if level >= LEVELS || row > 1 {
        return false;
    }
    if SPECIALTY.contains(&slot) {
        return level < D;
    }
    if wide && (slot == 17 || slot == 18) && level == D {
        return false;
    }
    SLOT_ROWS
        .get(slot)
        .is_some_and(|rows| rows[level] & (1 << row) != 0)
}

/// One part's model row: the slot it sits in, the part (an index into the
/// database), the row, and the hash each level names (0 where the row names
/// none).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Family {
    pub slot: u8,
    pub part: usize,
    pub row: u8,
    pub names: [u32; LEVELS],
}

impl Family {
    /// `0x634800`'s entries for the row ([`table_entries`]).
    pub fn entries(&self, held: impl Fn(u32) -> bool) -> [Option<u32>; LEVELS] {
        table_entries(self.names, held)
    }
}

/// `0x634800`'s entries for one row's four names (0 where it names none):
/// each level the hash of the solid made there, the level above's where
/// the geometry (`held`) lacks a named one (`0x634A8A..0x634AB9`), none
/// where the row names none or level 0 is missing. The same for every row
/// the table fills: a car's own part's, a shared folder's piece's, a rim's
/// (slot 29's two rows) and a decal layout's.
pub fn table_entries(names: [u32; LEVELS], held: impl Fn(u32) -> bool) -> [Option<u32>; LEVELS] {
    let mut entries = [None; LEVELS];
    for level in 0..LEVELS {
        let name = names[level];
        if name == 0 {
            continue;
        }
        entries[level] = if held(name) {
            Some(name)
        } else if level > 0 {
            entries[level - 1]
        } else {
            None
        };
    }
    entries
}

/// The reverse index: every part the car's owners own in every slot the
/// table fills, each row's names, kept for the rows whose solids the
/// geometry holds, and each held hash's row and level.
#[derive(Clone, Debug, Default)]
pub struct Families {
    pub families: Vec<Family>,
    by_hash: HashMap<u32, (usize, usize)>,
    /// Held hashes a second row also names, with other names beside them.
    /// On every car these are its 23 carbon fibre hoods (`CARBONFIBRE`):
    /// each names its plain hood's A and `_CF_B`, `_CF_C`, which no
    /// geometry holds, so the original draws a carbon hood's A at B and C.
    /// Ours: the hash keeps the row that holds more of its names (the
    /// first on a tie), the plain hood's, which is the one the port fits
    /// (carbon fibre parked, item 18).
    pub shared: usize,
}

impl Families {
    /// The car's rows: the owners the table `0x34607` names for each slot
    /// (`OwnerTable::owners_of`, `0x6101E0`), each owner's parts of the
    /// slot's database type (`car_rating::DB_SLOT`, `0x802960`), both rows.
    /// The family exclusions (`0x61B670`) are not applied: an excluded part
    /// is never fitted, and its rows name only its own solids. `held` is
    /// the full-name hashes the geometry's solid headers carry
    /// (`car_markers::solid_headers`).
    pub fn build(
        db: &PartsDatabase,
        owners: &OwnerTable,
        car_hash: u32,
        held: &HashSet<u32>,
    ) -> Self {
        let mut out = Families::default();
        for slot in (0..SLOTS).filter(|&slot| filled(slot)) {
            let db_slot = DB_SLOT[slot];
            let slot_owners = owners.owners_of(car_hash, slot as u32);
            for (part_index, part) in db.parts.iter().enumerate() {
                if part.slot != db_slot
                    || !db
                        .owner_hash(part)
                        .is_some_and(|owner| slot_owners.contains(&owner))
                {
                    continue;
                }
                for row in 0..2u8 {
                    let names: [u32; LEVELS] = std::array::from_fn(|level| {
                        db.owner_lod_hash(part, row == 1, level).unwrap_or(0)
                    });
                    if !names.iter().any(|name| *name != 0 && held.contains(name)) {
                        continue;
                    }
                    let family = out.families.len();
                    out.families.push(Family {
                        slot: slot as u8,
                        part: part_index,
                        row,
                        names,
                    });
                    let holds = |names: &[u32; LEVELS]| {
                        names
                            .iter()
                            .filter(|name| **name != 0 && held.contains(name))
                            .count()
                    };
                    for (level, &name) in names.iter().enumerate() {
                        if name == 0 || !held.contains(&name) {
                            continue;
                        }
                        match out.by_hash.get(&name) {
                            Some(&(first, _)) if out.families[first].names != names => {
                                out.shared += 1;
                                if holds(&names) > holds(&out.families[first].names) {
                                    out.by_hash.insert(name, (family, level));
                                }
                            }
                            Some(_) => {}
                            None => {
                                out.by_hash.insert(name, (family, level));
                            }
                        }
                    }
                }
            }
        }
        out
    }

    /// [`Families::entry`] on the row a carbon fibre hood names (item
    /// 212): of the rows sharing the chosen solid's hash as their A, the
    /// one holding the fewest names, whose `_CF_B` and `_CF_C` no geometry
    /// holds, so its B and C are its A (`0x634A8A..0x634AB9`), where the
    /// reverse index keeps the plain twin's row for that A.
    pub fn carbon_entry(&self, index: usize, hashes: &[u32], level: usize) -> Option<usize> {
        let hash = hashes.get(index).copied().filter(|hash| *hash != 0)?;
        let held = |name: u32| hashes.contains(&name);
        let row = self
            .families
            .iter()
            .filter(|family| family.names[0] == hash)
            .min_by_key(|family| {
                family
                    .names
                    .iter()
                    .filter(|&&name| name != 0 && held(name))
                    .count()
            })?;
        match row.entries(held).get(level).copied().flatten()? {
            name if name == hash => Some(index),
            name => hashes.iter().position(|&known| known == name),
        }
    }

    /// A held hash's row and the level it is that row's solid at.
    pub fn find(&self, hash: u32) -> Option<(&Family, usize)> {
        let &(family, level) = self.by_hash.get(&hash)?;
        Some((&self.families[family], level))
    }

    /// The table's entry at `level` for one chosen solid's row
    /// (`0x634800`), the main loop's gate not asked: the solid's index, or
    /// `None` where the entry is empty. A slot drawn by a pass of its own
    /// takes its solids here at that pass's level: the wheels (29, 30) at
    /// the companion's level held to C, the brakes (27, 28) at B or nearer
    /// (R6, `racer_look::lod`); the exhaust (16) at A, `entry(.., 0)`,
    /// whenever the body's level is 1 or nearer ([`exhaust_drawn`],
    /// `0x6244D5`), its entry at B being empty. Ours: at or above the
    /// chosen solid's own level it is the chosen solid, which stands for
    /// the A entry the main loop tests (`0x6230A2`), so a row whose A the
    /// geometry lacks (the door-filling bodies) keeps drawing what the port
    /// draws at A. `None` too for a solid no row names ([`Families::find`]).
    pub fn entry(&self, index: usize, hashes: &[u32], level: usize) -> Option<usize> {
        let hash = hashes.get(index).copied().filter(|hash| *hash != 0)?;
        let (family, own) = self.find(hash)?;
        if level <= own {
            return Some(index);
        }
        let entries = family.entries(|name| hashes.contains(&name));
        match entries.get(level).copied().flatten()? {
            name if name == hash => Some(index),
            name => hashes.iter().position(|&known| known == name),
        }
    }

    /// The solids drawn at `level` for the port's chosen solids at A
    /// (indices into the car's parsed parts, `hashes` their full-name hashes
    /// and `names` their clipped names): each chosen solid's row's entry at
    /// `level` ([`Families::entry`]), dropped where the level does not draw
    /// its slot and row ([`drawn`]: the slots of the passes of their own
    /// with it) or the entry is empty. Level 0 is `chosen` as it is. `wide`
    /// is a wide body fitted above level 0 (`config +0x5A8`, `0x622F63`).
    pub fn level_of(
        &self,
        chosen: &[usize],
        hashes: &[u32],
        names: &[&str],
        level: usize,
        wide: bool,
    ) -> Level {
        let (pairs, by_name) = self.level_pairs(chosen, hashes, names, level, wide);
        let mut solids: Vec<usize> = pairs.into_iter().map(|(_, solid)| solid).collect();
        solids.sort_unstable();
        solids.dedup();
        Level { solids, by_name }
    }

    /// [`Families::level_of`] with each solid beside the chosen A solid it
    /// stands for, in `chosen`'s order, a solid two chosen ones share kept
    /// once with the first: the render build places each by the A's
    /// group and seat (`player_car::CarSource::build`'s levels). The second
    /// value is [`Level::by_name`].
    pub fn level_pairs(
        &self,
        chosen: &[usize],
        hashes: &[u32],
        names: &[&str],
        level: usize,
        wide: bool,
    ) -> (Vec<(usize, usize)>, usize) {
        if level == 0 {
            return (chosen.iter().map(|&index| (index, index)).collect(), 0);
        }
        let mut pairs = Vec::<(usize, usize)>::new();
        let mut named = 0;
        for &index in chosen {
            let hash = hashes.get(index).copied().unwrap_or(0);
            let solid = match self.find(hash) {
                None => {
                    named += 1;
                    by_name(names, index, level)
                }
                Some((family, _))
                    if drawn(
                        usize::from(family.slot),
                        usize::from(family.row),
                        level,
                        wide,
                    ) =>
                {
                    self.entry(index, hashes, level)
                }
                Some(_) => None,
            };
            if let Some(solid) = solid.filter(|solid| pairs.iter().all(|(_, known)| known != solid))
            {
                pairs.push((index, solid));
            }
        }
        (pairs, named)
    }
}

/// A level's solids, and how many chosen solids no row names.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Level {
    pub solids: Vec<usize>,
    /// Chosen solids found by name, not by a row.
    pub by_name: usize,
}

/// Ours, for a solid no row names: the same name with each level's letter,
/// a missing one taking the level above's as the table does, down to the
/// chosen solid's own; a clipped name, which keeps no letter, stays as it
/// is.
fn by_name(names: &[&str], index: usize, level: usize) -> Option<usize> {
    let name = *names.get(index)?;
    let bytes = name.as_bytes();
    let letter = match bytes {
        [.., b'_', letter @ b'A'..=b'D'] => usize::from(letter - b'A'),
        _ => return Some(index),
    };
    if level <= letter {
        return Some(index);
    }
    let key = &name[..name.len() - 2];
    (letter + 1..=level)
        .rev()
        .find_map(|at| {
            let wanted = format!("{key}_{}", char::from(b'A' + at as u8));
            names.iter().position(|known| *known == wanted)
        })
        .or(Some(index))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bumpers, trunk, skirt and hood are not drawn at D, the hood's
    /// second row only at A, and the specialty pass stops at C.
    #[test]
    fn d_drops_the_bumpers_the_trunk_the_skirt_and_the_hood() {
        for slot in [1, 2, 9, 10, 11] {
            for row in 0..2 {
                assert!(drawn(slot, row, 0, false));
                assert!(!drawn(slot, row, D, false), "{slot}");
            }
        }
        assert!(drawn(9, 0, 2, false) && !drawn(9, 1, 1, false));
        for slot in SPECIALTY {
            assert!(drawn(slot, 1, 2, false) && !drawn(slot, 0, D, false));
        }
        for slot in [0, 5, 6, 14, 15, 17, 18, 23, 24, 47, 62] {
            assert!(
                drawn(slot, 0, D, false) && drawn(slot, 1, D, false),
                "{slot}"
            );
        }
        assert!(drawn(8, 0, D, false) && !drawn(8, 1, 0, false));
        assert!(!filled(35) && !filled(46) && filled(34) && filled(47));
    }

    fn family(slot: u8, names: [u32; LEVELS]) -> Family {
        Family {
            slot,
            part: 0,
            row: 0,
            names,
        }
    }

    /// `0x634800`'s fallback: a missing B takes A's solid, a missing C
    /// B's, an unnamed D nothing, and a missing A leaves the row empty.
    #[test]
    fn a_missing_level_takes_the_level_above() {
        let held = |hash: u32| [10, 30].contains(&hash);
        let row = family(5, [10, 20, 30, 0]);
        assert_eq!(row.entries(held), [Some(10), Some(10), Some(30), None]);
        let row = family(5, [10, 30, 40, 50]);
        assert_eq!(row.entries(held), [Some(10), Some(30), Some(30), Some(30)]);
        let row = family(5, [10, 20, 40, 50]);
        assert_eq!(row.entries(held), [Some(10), Some(10), Some(10), Some(10)]);
        let row = family(5, [11, 30, 0, 50]);
        assert_eq!(row.entries(held), [None, Some(30), None, None]);

        // The same through `level_of`: solids 0 to 2 are A, C and a lone D.
        let families = Families {
            families: vec![family(5, [10, 20, 30, 0]), family(0, [0, 0, 0, 60])],
            by_hash: [(10, (0, 0)), (30, (0, 2)), (60, (1, 3))].into(),
            shared: 0,
        };
        let hashes = [10, 30, 60];
        let names = ["CAR_BODY_A", "CAR_BODY_C", "CAR_BASE_D"];
        let at = |level| {
            families
                .level_of(&[0], &hashes, &names, level, false)
                .solids
        };
        assert_eq!(at(0), [0]);
        assert_eq!(at(1), [0], "B missing gives A");
        assert_eq!(at(2), [1]);
        assert!(at(3).is_empty(), "an unnamed D gives none");

        // A chosen C solid (a door-filling body) stays itself above C.
        let chosen = families.level_of(&[1], &hashes, &names, 1, false);
        assert_eq!(chosen.solids, [1]);
        assert_eq!(chosen.by_name, 0);
        // A slot not drawn at D drops a solid that has one.
        let bumper = Families {
            families: vec![family(1, [10, 20, 30, 60])],
            by_hash: [(10, (0, 0)), (30, (0, 2)), (60, (0, 3))].into(),
            shared: 0,
        };
        assert!(bumper
            .level_of(&[0], &hashes, &names, 3, false)
            .solids
            .is_empty());
    }

    /// A solid no row names goes by its name, falling back the same way,
    /// and is counted; a clipped name keeps the solid.
    #[test]
    fn a_solid_no_row_names_goes_by_name() {
        let families = Families::default();
        let names = ["X_LAMP_A", "X_LAMP_C", "X_KIT00_HEADLIGHT_LEF"];
        let hashes = [1, 2, 3];
        let level = families.level_of(&[0, 2], &hashes, &names, 1, false);
        assert_eq!(level.solids, [0, 2]);
        assert_eq!(level.by_name, 2);
        assert_eq!(
            families.level_of(&[0], &hashes, &names, 3, false).solids,
            [1]
        );
    }

    const GLOBALB: &str = "../nfsu2/GLOBAL/GLOBALB.BUN";

    /// A car's stock A as the racers load it (`car_body::select` over the
    /// runtime's stock selection, `player_car::CarSource`'s, the decals'
    /// layouts left to the decals), and its rows.
    struct Car {
        parts: Vec<gizmo_nfs::types::NfsMeshPart>,
        hashes: Vec<u32>,
        chosen: Vec<usize>,
        families: Families,
    }

    impl Car {
        fn names(&self) -> Vec<&str> {
            self.parts.iter().map(|part| part.name.as_str()).collect()
        }

        /// The vertices drawn at each level.
        fn vertices(&self) -> [usize; LEVELS] {
            let names = self.names();
            std::array::from_fn(|level| {
                let drawn =
                    self.families
                        .level_of(&self.chosen, &self.hashes, &names, level, false);
                assert_eq!(drawn.by_name, 0, "level {level}");
                drawn
                    .solids
                    .iter()
                    .map(|&index| self.parts[index].positions.len())
                    .sum()
            })
        }
    }

    fn car(db: &PartsDatabase, owners: &OwnerTable, name: &str) -> Option<Car> {
        use crate::car_body::{part_hashes, select, Catalogue, Fitted};
        let geometry = std::fs::read(format!("../nfsu2/CARS/{name}/GEOMETRY.BIN")).ok()?;
        let headers = crate::car_markers::solid_headers(&geometry);
        let parts = gizmo_nfs::parse_geometry(&geometry).expect("geometry");
        let names: Vec<&str> = parts.iter().map(|part| part.name.as_str()).collect();
        let hashes = part_hashes(&names, &headers);
        let held: HashSet<u32> = headers.iter().map(|header| header.hash).collect();
        let catalogue = Catalogue::build(db, Some(owners), name, &held);
        let stock: Vec<usize> = gizmo_nfs::select_stock_car(&parts)
            .iter()
            .filter(|part| !part.name.to_ascii_uppercase().contains("_DECAL_"))
            .filter_map(|part| parts.iter().position(|p| std::ptr::eq(p, *part)))
            .collect();
        let triangles: Vec<usize> = parts.iter().map(|part| part.triangle_count()).collect();
        let skip = |index: usize| gizmo_nfs::group_of(&parts[index].name) == gizmo_nfs::Grp::Skip;
        let chosen = select(
            &stock,
            &hashes,
            &triangles,
            &skip,
            &catalogue,
            &Fitted::default(),
        );
        let families = Families::build(db, owners, crate::car_parts_db::bstring_hash(name), &held);
        Some(Car {
            parts,
            hashes,
            chosen,
            families,
        })
    }

    fn database() -> Option<(Vec<u8>, PartsDatabase, OwnerTable)> {
        let globalb = std::fs::read(GLOBALB).ok()?;
        let db = PartsDatabase::parse(&globalb).expect("database");
        let owners = OwnerTable::parse(&globalb).expect("owners");
        Some((globalb, db, owners))
    }

    /// The 240SX: every chosen solid has a row, each level holds fewer
    /// vertices than the one above, D has no bumpers, trunk, skirt or hood,
    /// the wheel is left to its own pass with its C for D, and the styled
    /// hoods keep the plain row over the carbon fibre one.
    #[test]
    fn the_240sx_coarsens_level_by_level() {
        let Some((_, db, owners)) = database() else {
            return;
        };
        let car = car(&db, &owners, "240SX").expect("240SX");
        let names = car.names();
        for &index in &car.chosen {
            assert!(
                car.families.find(car.hashes[index]).is_some(),
                "{} has no row",
                names[index]
            );
        }
        let verts = car.vertices();
        assert!(verts.windows(2).all(|pair| pair[1] < pair[0]), "{verts:?}");
        let at_d = car
            .families
            .level_of(&car.chosen, &car.hashes, &names, D, false);
        for &index in &at_d.solids {
            let (family, _) = car.families.find(car.hashes[index]).expect("a row");
            assert!(
                ![1, 2, 9, 10, 11].contains(&family.slot),
                "{} at D",
                names[index]
            );
        }
        let body = names.iter().position(|name| *name == "240SX_KIT00_BODY_A");
        let body_d = names.iter().position(|name| *name == "240SX_KIT00_BODY_D");
        assert!(body_d.is_some() && at_d.solids.contains(&body_d.unwrap()));
        assert!(!at_d.solids.contains(&body.unwrap()));

        // The wheel: drawn by its own pass, so not in a level's set, but
        // its row's C is there for the wheel level, and D names none.
        let wheel = names
            .iter()
            .position(|name| *name == "240SX_KIT00_FRONT_WHEEL_A")
            .expect("wheel");
        assert!(car.chosen.contains(&wheel));
        assert!(!at_d.solids.contains(&wheel));
        let wheel_c = car.families.entry(wheel, &car.hashes, 2).expect("C");
        assert_eq!(names[wheel_c], "240SX_KIT00_FRONT_WHEEL_C");
        assert_eq!(car.families.entry(wheel, &car.hashes, D), None);

        // The carbon fibre hoods share the plain hoods' A.
        assert_eq!(car.families.shared, 23);
        let style = crate::car_parts_db::bstring_hash("240SX_STYLE02_HOOD_A");
        let (row, own) = car.families.find(style).expect("STYLE02");
        assert_eq!(own, 0);
        assert_eq!(
            row.names[1],
            crate::car_parts_db::bstring_hash("240SX_STYLE02_HOOD_B")
        );
    }

    /// Item 212: a carbon fibre hood draws its A at B and C, where the
    /// plain twin's row, which the reverse index keeps, draws its B.
    #[test]
    fn a_carbon_hood_keeps_its_a() {
        let Some((_, db, owners)) = database() else {
            return;
        };
        let car = car(&db, &owners, "240SX").expect("240SX");
        let names = car.names();
        let a = names
            .iter()
            .position(|name| *name == "240SX_STYLE02_HOOD_A")
            .expect("STYLE02");
        let plain = car.families.entry(a, &car.hashes, 1).expect("B");
        assert_eq!(names[plain], "240SX_STYLE02_HOOD_B");
        assert_eq!(car.families.carbon_entry(a, &car.hashes, 1), Some(a));
        assert_eq!(car.families.carbon_entry(a, &car.hashes, 2), Some(a));
    }

    /// Every player car with a folder: every chosen solid found by a row
    /// (the names clipped before their level's letter among them), each
    /// level under the one above, and only the carbon fibre hoods sharing
    /// a name.
    #[test]
    fn every_car_finds_its_rows() {
        let Some((globalb, db, owners)) = database() else {
            return;
        };
        let mut cars = 0;
        for (_, name) in crate::car_suspension::player_car_names(&globalb) {
            let Some(car) = car(&db, &owners, &name) else {
                continue;
            };
            let verts = car.vertices();
            assert!(
                verts.windows(2).all(|pair| pair[1] < pair[0]),
                "{name} {verts:?}"
            );
            assert_eq!(car.families.shared, 23, "{name}");
            cars += 1;
        }
        assert!(cars >= 29, "{cars}");
    }

    /// The exhaust is its own pass's (`0x6244D5`): no level of the main
    /// loop draws it, its rows name only an A on every car but the Hummer,
    /// which has no exhaust, so its entry at B, C and D is empty, and the
    /// pass draws the chosen A at A and B and nothing at C and D.
    #[test]
    fn the_exhaust_draws_its_a_at_a_and_b() {
        assert!(exhaust_drawn(0) && exhaust_drawn(1));
        assert!(!exhaust_drawn(2) && !exhaust_drawn(D));
        for level in 0..LEVELS {
            assert!(!drawn(EXHAUST, 0, level, false) && !drawn(EXHAUST, 1, level, true));
        }
        let Some((globalb, db, owners)) = database() else {
            return;
        };
        let mut exhausts = 0;
        let mut without = Vec::new();
        for (_, name) in crate::car_suspension::player_car_names(&globalb) {
            let Some(car) = car(&db, &owners, &name) else {
                continue;
            };
            let before = exhausts;
            let names = car.names();
            let levels: Vec<Vec<usize>> = (0..LEVELS)
                .map(|level| {
                    car.families
                        .level_of(&car.chosen, &car.hashes, &names, level, false)
                        .solids
                })
                .collect();
            for &index in &car.chosen {
                let (family, own) = car.families.find(car.hashes[index]).expect("a row");
                if usize::from(family.slot) != EXHAUST {
                    continue;
                }
                assert_eq!(own, 0, "{}", names[index]);
                assert_eq!(car.families.entry(index, &car.hashes, 0), Some(index));
                for level in 1..LEVELS {
                    assert!(!levels[level].contains(&index), "{} {level}", names[index]);
                    assert_eq!(
                        car.families.entry(index, &car.hashes, level),
                        None,
                        "{} {level}",
                        names[index]
                    );
                }
                exhausts += 1;
            }
            if exhausts == before {
                without.push(name);
            }
        }
        // The Hummer's geometry holds no exhaust solid.
        assert_eq!(without, ["HUMMER"]);
        assert!(exhausts >= 28, "{exhausts}");
    }

    /// The seeded hash is the spelt one: a car's part with its owner's name
    /// in front, a shared folder's with the folder's.
    #[test]
    fn the_owners_hash_is_the_spelt_name() {
        let Some(globalb) = std::fs::read(GLOBALB).ok() else {
            return;
        };
        let db = PartsDatabase::parse(&globalb).expect("database");
        let mut checked = 0;
        for owner in ["240SX", "SPOILER", "ROOF", "MIRRORS_POST"] {
            let hash = crate::car_parts_db::bstring_hash(owner);
            for part in db.parts.iter().filter(|part| {
                part.kind == crate::car_parts_db::kind::CAR && db.owner_hash(part) == Some(hash)
            }) {
                for level in 0..LEVELS {
                    for secondary in [false, true] {
                        assert_eq!(
                            db.owner_lod_hash(part, secondary, level),
                            db.lod_hash(part, owner, secondary, level)
                        );
                        checked += 1;
                    }
                }
            }
        }
        assert!(checked > 1000, "{checked}");
    }
}
