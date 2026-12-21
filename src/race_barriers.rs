//! The races' barriers (item 90): what a race switches on for its track.
//!
//! Race setup (`0x578060`) formats `BARRIERS_<track>` and
//! `PLAYER_BARRIERS_<track>` from the track-info's `+0x8A` and switches each
//! on twice over (`tools/research-races/RACES.md` R1 and R2, checked with
//! `barriergroups`):
//!
//! - its **scenery group** (`0x34108`, `scenery_groups`): `0x5710A0` clears
//!   `0x10` on every member, the bit every view's cull mask carries, so the
//!   barrier models and the start and finish banners are drawn;
//! - its **collision group** (`0x3412F` in the region's bundle, 32 bytes a
//!   group, the name's hash at +0): +8 is set when the class table at
//!   `0x800E00` gives the name's prefix a 1 (`BARRIERS_` and
//!   `PLAYER_BARRIERS_` do, `FREE_ROAM` does not), and the collision and
//!   surface queries (`0x5E0D30`, `0x5E72E0`) take a `0x34134` polygon only
//!   when its first byte, its group, is 0 or a group that is on.
//!
//! The streamer starts every group but 0 off (`0x5D8350`). Free roam, race
//! kind 0, switches on its own track's two (4000's, which Bayview does not
//! have), then in a career `FREE_ROAM`, or at stage 0 `FREE_ROAM_STAGE0A`
//! (`FREE_ROAM_STAGE0` once the career has a car of its own, `0x86347D`:
//! the crib's beam with the lot's), and
//! `BARRIERS_CAREER<stage>` ([`setup_names`]; N21's district packet,
//! `n21_district_spec.json`). Bayview has `BARRIERS_CAREER0` to `4`: the
//! road blocks that keep the first stages in their districts, 33, 33, 19, 16
//! and 8 scenery members and 50, 50, 23, 20 and 14 wall polygons
//! (`0x3412F` groups 120 to 124); `FREE_ROAM` is the shop beams, the
//! spotlights and three street posts. A race switches on its track's alone.
//!
//! A region's cook keeps every switchable group apart: the groups of every
//! track raced in it ([`tracks`]: each number with a `BARRIERS_<n>` or
//! `PLAYER_BARRIERS_<n>` group in its `0x3412F`) and the free-roam groups
//! ([`FREE_ROAM_GROUPS`]), each face and wall tagged with a number naming
//! the set of groups it belongs to; the runtime keeps the tags of the groups
//! its setup names ([`RaceBarriers::on_names`], [`On::stands`]). Polygons of
//! any other group (`BARRIERS_DEMO`) are left out, as the original leaves
//! them off.
//!
//! A tag was a byte, a bit a group, until the career's races (N4):
//! Bayview's 60 tracks have 119 groups, and their members more than 255
//! sets of them. A set's tag is its place in the order the cook first meets
//! it, the region's bundle read the same way by the cook and the runtime.
//!
//! A view's mask also carries the race's direction (`0x4888A0`): `0x08`
//! when it runs forward (`0x89E7A4` 0, free roam's too), `0x04` when
//! backward, so a member flagged `0x08` shows only on a backward race and
//! one flagged `0x04` only on a forward one: Region F's chevron boards are
//! both, a pair for each way round (item 184). The cook keeps such a member
//! with its set's tag and its direction in the tag's top two bits
//! ([`TAG_FORWARD`], [`TAG_BACKWARD`]), and a run keeps the members of its
//! own direction ([`On::stands`]). No member the player view draws anyway
//! carries a direction bit (`barriergroups`).
//!
//! A backward race also turns the track barriers round (`0x5DB4B0`, from
//! race setup's `0x5DFD00`): every instance flagged `0x0200`
//! ([`MIRRORED_BACKWARD`]) has its matrix's first row, its local X axis,
//! negated, so a chevron's arrows point the other way. Bayview's
//! `XO_TrackBarrier*` (5,622 instances), Region C's yellow chevron boards
//! (1,305) and Region F's red ones (1,211) carry it, the boards with no
//! direction bit (item 184). The cook keeps both: the instance as placed
//! tagged forward, its mirror backward, the static world's too (set 0).

use std::collections::{BTreeSet, HashMap};

use crate::scenery_groups::SceneryGroups;

/// The region bundle's collision groups.
pub const COLLISION_GROUPS_CHUNK: u32 = 0x0003_412F;
const COLLISION_GROUP_BYTES: usize = 0x20;

/// The bit every view's cull mask carries, which an enabled group clears.
const HIDDEN_UNLESS_ENABLED: u16 = 0x0010;

/// The direction bit a forward race's views cull on.
const BACKWARD_ONLY: u16 = 0x0008;

/// The direction bit a backward race's views cull on.
const FORWARD_ONLY: u16 = 0x0004;

/// A tag's bit for a member shown only on a forward race.
pub const TAG_FORWARD: u16 = 0x4000;

/// A tag's bit for a member shown only on a backward race.
pub const TAG_BACKWARD: u16 = 0x8000;

/// A tag's set, below its direction bits.
const TAG_SET: u16 = 0x3FFF;

/// The instance flag of the track barriers, which a backward race mirrors
/// (`0x5DB4B0`).
pub const MIRRORED_BACKWARD: u16 = 0x0200;

/// Whether a tag names a set of switchable groups, not only a direction
/// of the static world's.
pub fn switched(tag: u16) -> bool {
    tag & TAG_SET != 0
}

/// The tracks a region races on, by its groups: each number from 4000 to
/// 4999 with a `BARRIERS_<n>` or `PLAYER_BARRIERS_<n>` group, a collision
/// group (`0x3412F`) or a scenery group (`0x34108`: Region G's drift and drag
/// test tracks have only these), ascending.
pub fn tracks(bundle: &[u8], scenery: Option<&SceneryGroups>) -> Vec<u16> {
    let groups = collision_group_hashes(bundle);
    (4000u16..5000)
        .filter(|&track| {
            group_names(track).iter().any(|name| {
                groups.contains(&bstring_hash(name))
                    || scenery.is_some_and(|scenery| !scenery.instances(name).is_empty())
            })
        })
        .collect()
}

/// The free roam's groups (`0x578060`): switchable, cooked apart like a
/// track's.
pub const FREE_ROAM_GROUPS: [&str; 8] = [
    "FREE_ROAM",
    "FREE_ROAM_STAGE0",
    "FREE_ROAM_STAGE0A",
    "BARRIERS_CAREER0",
    "BARRIERS_CAREER1",
    "BARRIERS_CAREER2",
    "BARRIERS_CAREER3",
    "BARRIERS_CAREER4",
];

/// Free roam's track (`0x578060`'s track for race kind 0).
pub const FREE_ROAM_TRACK: u16 = 4000;

/// The groups world setup names (`0x578060`): the track's two; for free
/// roam (`race` false) in a career (`session` 1) `FREE_ROAM`, or at stage 0
/// `FREE_ROAM_STAGE0` once the career has a car of its own (`0x86347D`,
/// `career_garage::has_own_car`) and `FREE_ROAM_STAGE0A` before; then for
/// free roam `BARRIERS_CAREER<stage>`, stage 5 in a network session (8 or
/// `0x200`) with `0x850088` 8. No clamp: stages 5 and 6 name groups no
/// region has. The runtime is session 1, or a Free Run's 2 (`free_run`),
/// network mode 0.
pub fn setup_names(
    track: u16,
    race: bool,
    stage: i32,
    own_car: bool,
    session: u32,
    network: u32,
) -> Vec<String> {
    let mut names = group_names(track).to_vec();
    if race {
        return names;
    }
    if session == 1 {
        names.push(
            match (stage, own_car) {
                (0, false) => "FREE_ROAM_STAGE0A",
                (0, true) => "FREE_ROAM_STAGE0",
                _ => "FREE_ROAM",
            }
            .to_string(),
        );
    }
    let barrier_stage = if (session == 8 || session == 0x200) && network == 8 {
        5
    } else {
        stage
    };
    names.push(format!("BARRIERS_CAREER{barrier_stage}"));
    names
}

/// World setup's names again within a free-roam run (`0x5F8490`): the
/// career's group for the stage and car as they are now, the career's
/// walls (`BARRIERS_CAREER<n>`) kept as `loaded` named them. Ours: the
/// original switches the walls too, their collision with them
/// (`0x3412F +8`); a record's collision keeps only what stood at its load
/// and the merged world is built from it, so the walls follow the next
/// load (each race's relaunch) and drawn walls never part from solid ones.
pub fn regrouped(
    loaded: &[String],
    stage: i32,
    own_car: bool,
    session: u32,
    network: u32,
) -> Vec<String> {
    let walls = |name: &String| name.starts_with("BARRIERS_CAREER");
    let mut names: Vec<String> =
        setup_names(FREE_ROAM_TRACK, false, stage, own_car, session, network)
            .into_iter()
            .filter(|name| !walls(name))
            .collect();
    names.extend(loaded.iter().filter(|name| walls(name)).cloned());
    names
}

/// The groups a track switches on.
pub fn group_names(track: u16) -> [String; 2] {
    [
        format!("BARRIERS_{track}"),
        format!("PLAYER_BARRIERS_{track}"),
    ]
}

/// A region's switchable groups, two a track, group `i` the `i`th.
pub fn switchable(tracks: &[u16]) -> Vec<String> {
    tracks
        .iter()
        .flat_map(|&track| group_names(track))
        .collect()
}

/// The tags that stand in a run: tag 0, the static world, always; each
/// other where its set holds a group the run's track switches on and its
/// direction, if it has one, is the run's.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct On {
    sets: Vec<u64>,
    /// Whether the run's race is backward (`0x89E7A4` 1); free roam's is
    /// forward.
    backward: bool,
}

impl On {
    /// Free roam's: the static world alone.
    pub fn none() -> On {
        On::default()
    }

    pub fn stands(&self, tag: u16) -> bool {
        if tag == 0 {
            return true;
        }
        let other_way = if self.backward {
            TAG_FORWARD
        } else {
            TAG_BACKWARD
        };
        let set = tag & TAG_SET;
        tag & other_way == 0
            && (set == 0
                || self
                    .sets
                    .get(usize::from(set >> 6))
                    .is_some_and(|word| word & 1 << (set & 63) != 0))
    }

    fn set(&mut self, tag: u16) {
        let at = usize::from(tag >> 6);
        if self.sets.len() <= at {
            self.sets.resize(at + 1, 0);
        }
        self.sets[at] |= 1 << (tag & 63);
    }

    /// How many sets stand besides the static world's.
    pub fn count(&self) -> u32 {
        self.sets.iter().map(|word| word.count_ones()).sum()
    }
}

fn bstring_hash(name: &str) -> u32 {
    name.bytes().fold(0xFFFF_FFFF, |hash: u32, byte| {
        hash.wrapping_mul(33).wrapping_add(u32::from(byte))
    })
}

/// The `0x3412F` groups' name hashes, by index: empty without the chunk.
pub fn collision_group_hashes(bundle: &[u8]) -> Vec<u32> {
    let mut at = 0usize;
    while at + 8 <= bundle.len() {
        let id = u32::from_le_bytes([bundle[at], bundle[at + 1], bundle[at + 2], bundle[at + 3]]);
        let size = u32::from_le_bytes([
            bundle[at + 4],
            bundle[at + 5],
            bundle[at + 6],
            bundle[at + 7],
        ]) as usize;
        let Some(end) = (at + 8)
            .checked_add(size)
            .filter(|&end| end <= bundle.len())
        else {
            break;
        };
        if id == COLLISION_GROUPS_CHUNK {
            return bundle[at + 8..end]
                .chunks_exact(COLLISION_GROUP_BYTES)
                .map(|group| u32::from_le_bytes([group[0], group[1], group[2], group[3]]))
                .collect();
        }
        at = end;
    }
    Vec::new()
}

/// A region's barriers as its cook keeps them apart.
#[derive(Clone, Debug, Default)]
pub struct RaceBarriers {
    /// The tracks raced in the region, ascending.
    pub tracks: Vec<u16>,
    /// The switchable groups the region has, group `i` the `i`th.
    pub groups: Vec<String>,
    /// Each tag's groups, a bit a group: tag `t` is `sets[t - 1]`.
    sets: Vec<u128>,
    /// Each switchable scenery member's tag, by (section, instance).
    members: HashMap<(u16, u16), u16>,
    /// Each collision group's tag by its index: 0 for group 0, the static
    /// world; `None` for a group no run switches on.
    collision: Vec<Option<u16>>,
}

impl RaceBarriers {
    /// Out of the region's bundle and its scenery groups: every track it
    /// races on ([`tracks`]).
    pub fn build(bundle: &[u8], scenery: Option<&SceneryGroups>) -> Result<Self, String> {
        let tracks = tracks(bundle, scenery);
        // The groups the region has: `BARRIERS_4001`, for one, it has not.
        let collision_hashes = collision_group_hashes(bundle);
        let groups = switchable(&tracks)
            .into_iter()
            .chain(FREE_ROAM_GROUPS.iter().map(|name| name.to_string()))
            .filter(|name| {
                collision_hashes.contains(&bstring_hash(name))
                    || scenery.is_some_and(|scenery| !scenery.instances(name).is_empty())
            })
            .collect::<Vec<_>>();
        if groups.len() > 128 {
            return Err(format!(
                "{} switchable barrier groups, and a set holds 128",
                groups.len()
            ));
        }
        let mut sets = Vec::<u128>::new();
        let mut index = HashMap::<u128, u16>::new();
        let mut tag_of = |mask: u128| -> Result<u16, String> {
            if let Some(&tag) = index.get(&mask) {
                return Ok(tag);
            }
            if sets.len() >= usize::from(TAG_SET) {
                return Err(format!("more than {TAG_SET} sets of barrier groups"));
            }
            sets.push(mask);
            let tag = sets.len() as u16;
            index.insert(mask, tag);
            Ok(tag)
        };
        // The collision groups first, each its own set, in the table's
        // order; then the scenery members' sets, the members in order.
        let hashes = groups
            .iter()
            .enumerate()
            .map(|(index, name)| (bstring_hash(name), 1u128 << index))
            .collect::<HashMap<_, _>>();
        let mut collision = Vec::new();
        for (index, hash) in collision_hashes.iter().enumerate() {
            collision.push(if index == 0 {
                Some(0)
            } else {
                match hashes.get(hash) {
                    Some(&mask) => Some(tag_of(mask)?),
                    None => None,
                }
            });
        }
        let mut masks = HashMap::<(u16, u16), u128>::new();
        if let Some(scenery) = scenery {
            for (index, name) in groups.iter().enumerate() {
                for key in scenery.instances(name) {
                    *masks.entry(key).or_insert(0) |= 1 << index;
                }
            }
        }
        let mut keys = masks.keys().copied().collect::<Vec<_>>();
        keys.sort_unstable();
        let mut members = HashMap::new();
        for key in keys {
            members.insert(key, tag_of(masks[&key])?);
        }
        Ok(Self {
            tracks,
            groups,
            sets,
            members,
            collision,
        })
    }

    /// Whether any group is kept apart at all.
    pub fn is_empty(&self) -> bool {
        self.groups.is_empty()
    }

    /// How many sets the tags name.
    pub fn sets(&self) -> usize {
        self.sets.len()
    }

    /// The tags that stand on `track`'s run, `backward` or not: those whose
    /// set holds one of its two groups; the static world's alone with none.
    pub fn on(&self, track: Option<u16>, backward: bool) -> On {
        match track {
            Some(track) => self.on_names(&group_names(track), backward),
            None => On::none(),
        }
    }

    /// The tags that stand when the groups `names` are switched on
    /// ([`setup_names`]) for a run `backward` or not: those whose set holds
    /// one of them, of the run's direction.
    pub fn on_names(&self, names: &[String], backward: bool) -> On {
        let mut on = On {
            backward,
            ..On::none()
        };
        let mask = self
            .groups
            .iter()
            .enumerate()
            .filter(|(_, name)| names.contains(name))
            .fold(0u128, |mask, (index, _)| mask | 1 << index);
        for (at, &set) in self.sets.iter().enumerate() {
            if set & mask != 0 {
                on.set(at as u16 + 1);
            }
        }
        on
    }

    /// The groups a tag stands for.
    pub fn names_of(&self, tag: u16) -> Vec<&str> {
        let Some(&set) = (tag & TAG_SET)
            .checked_sub(1)
            .and_then(|at| self.sets.get(usize::from(at)))
        else {
            return Vec::new();
        };
        self.groups
            .iter()
            .enumerate()
            .filter(|(index, _)| set & 1 << index != 0)
            .map(|(_, name)| name.as_str())
            .collect()
    }

    /// An instance's tag and flags as the cook takes it: a member of a
    /// switchable group that is hidden until its group is on loses `0x10`,
    /// as the switch clears it, and carries its set's tag, with the
    /// direction it alone shows in when it has one. A member drawn anyway
    /// stays the static world's, and one flagged for neither direction,
    /// which no view shows, stays hidden.
    pub fn instance(&self, section: i32, instance: usize, flags: u16) -> (u16, u16) {
        let key = (u16::try_from(section).ok(), u16::try_from(instance).ok());
        let tag = match key {
            (Some(section), Some(instance)) => {
                self.members.get(&(section, instance)).copied().unwrap_or(0)
            }
            _ => 0,
        };
        let direction = match (flags & FORWARD_ONLY != 0, flags & BACKWARD_ONLY != 0) {
            (false, false) => Some(0),
            (true, false) => Some(TAG_FORWARD),
            (false, true) => Some(TAG_BACKWARD),
            (true, true) => None,
        };
        match direction {
            Some(direction) if tag != 0 && flags & HIDDEN_UNLESS_ENABLED != 0 => {
                (tag | direction, flags & !HIDDEN_UNLESS_ENABLED)
            }
            _ => (0, flags),
        }
    }

    /// A collision polygon's tag by its group byte (a polygon's first):
    /// `None` when its group is one no run switches on, or past the table.
    pub fn polygon_bits(&self, group: u8) -> Option<u16> {
        if group == 0 {
            return Some(0);
        }
        self.collision.get(group as usize).copied().flatten()
    }

    /// World setup run again within a run (`0x5F8490`, the free-roam
    /// return, calls `0x5782B0`: the teardown, then `0x578060` with the
    /// career as it is now): the sections holding a scenery member that
    /// stands under one run's switches and not the other's. A record keeps
    /// only what stood at its load (`record_cook::keep_barriers`), so these
    /// sections' records are read again; the original flips the members'
    /// hide bit in place (`0x5710A0`, `0x5710E0`, `0x5DB0E0`).
    pub fn sections_changed(&self, before: &On, after: &On) -> BTreeSet<u16> {
        self.members
            .iter()
            .filter(|&(_, &tag)| before.stands(tag) != after.stands(tag))
            .map(|(&(section, _), _)| section)
            .collect()
    }

    /// Whether a collision group's standing differs between two runs'
    /// switches: free roam's own groups carry none (`0x800E00`'s classes
    /// give `FREE_ROAM` 0), the career's barriers do.
    pub fn collision_changed(&self, before: &On, after: &On) -> bool {
        self.collision
            .iter()
            .flatten()
            .any(|&tag| before.stands(tag) != after.stands(tag))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A member shown in one direction alone carries it in its tag and
    /// stands only in a run of that direction (item 184, `0x4888A0`); one
    /// flagged both ways stays hidden, one drawn anyway the static world's.
    #[test]
    fn a_member_stands_in_its_own_direction() {
        let barriers = RaceBarriers {
            tracks: vec![4601],
            groups: group_names(4601).to_vec(),
            sets: vec![1],
            members: HashMap::from([((1, 0), 1)]),
            collision: vec![Some(0)],
        };
        let forward = barriers.on(Some(4601), false);
        let backward = barriers.on(Some(4601), true);
        let either = barriers.instance(1, 0, 0x0010);
        let ahead = barriers.instance(1, 0, 0x0010 | FORWARD_ONLY);
        let behind = barriers.instance(1, 0, 0x0010 | BACKWARD_ONLY);
        assert_eq!(either, (1, 0));
        assert_eq!(ahead, (1 | TAG_FORWARD, FORWARD_ONLY));
        assert_eq!(behind, (1 | TAG_BACKWARD, BACKWARD_ONLY));
        assert!(forward.stands(either.0) && backward.stands(either.0));
        assert!(forward.stands(ahead.0) && !backward.stands(ahead.0));
        assert!(!forward.stands(behind.0) && backward.stands(behind.0));
        assert_eq!(barriers.names_of(behind.0), vec!["BARRIERS_4601"]);
        assert_eq!(barriers.instance(1, 0, 0x001C), (0, 0x001C));
        assert_eq!(barriers.instance(1, 0, FORWARD_ONLY), (0, FORWARD_ONLY));
        // Another track's run keeps neither.
        let other = barriers.on(Some(4602), true);
        assert!(!other.stands(behind.0) && !other.stands(either.0));
        // The static world's track barriers stand one way round in every
        // run, free roam forward.
        let free = barriers.on(None, false);
        assert!(free.stands(TAG_FORWARD) && !free.stands(TAG_BACKWARD));
        assert!(!other.stands(TAG_FORWARD) && other.stands(TAG_BACKWARD));
        assert!(!switched(TAG_BACKWARD) && switched(behind.0));
    }

    fn region(name: &str) -> Option<(Vec<u8>, RaceBarriers)> {
        let bundle = std::fs::read(format!("../nfsu2/TRACKS/{name}.BUN")).ok()?;
        let scenery = SceneryGroups::parse(&bundle).expect("the region's groups");
        let barriers = RaceBarriers::build(&bundle, Some(&scenery)).expect("barriers");
        Some((bundle, barriers))
    }

    /// Region G's groups name fourteen tracks, its thirteen with routes and
    /// 4707, which has none (R1's census), the test runs' three among them;
    /// Bayview's its sixty, 119 groups (`BARRIERS_4001` absent, R1).
    #[test]
    fn a_region_races_on_its_own_tracks() {
        if let Some((_, g)) = region("L4RG") {
            assert_eq!(
                g.tracks,
                vec![
                    4701, 4702, 4703, 4704, 4705, 4707, 4708, 4709, 4711, 4712, 4713, 4714, 4715,
                    4716
                ]
            );
            for profile in 0..5 {
                let track = crate::test_track::setup(profile).track as u16;
                assert!(g.tracks.contains(&track), "{track}");
            }
        }
        if let Some((bundle, a)) = region("L4RA") {
            // The sixty with routes and four more named only in its groups.
            assert_eq!(a.tracks.len(), 64);
            for track in [4014, 4101, 4174, 4088] {
                assert!(a.tracks.contains(&track), "{track}");
            }
            let groups = collision_group_hashes(&bundle);
            let collision = a
                .groups
                .iter()
                .filter(|name| groups.contains(&bstring_hash(name)))
                .count();
            // 119 tracks' and the career's five (`0x3412F` 120 to 124).
            assert_eq!(collision, 124);
            assert!(a.groups.len() <= 128, "{}", a.groups.len());
            assert!(
                a.sets() > 255 && a.sets() < usize::from(u16::MAX),
                "{}",
                a.sets()
            );
        }
    }

    /// A track's run stands its own groups' tags and no other track's; free
    /// roam stands the static world alone.
    #[test]
    fn a_track_stands_its_own_groups() {
        let Some((bundle, a)) = region("L4RA") else {
            return;
        };
        let hashes = collision_group_hashes(&bundle);
        let tag = |name: &str| {
            let index = hashes
                .iter()
                .position(|&hash| hash == bstring_hash(name))
                .expect(name);
            a.polygon_bits(index as u8).expect(name)
        };
        let on = a.on(Some(4014), false);
        assert!(on.stands(0));
        assert!(on.stands(tag("BARRIERS_4014")) && on.stands(tag("PLAYER_BARRIERS_4014")));
        assert!(!on.stands(tag("BARRIERS_4101")));
        assert_eq!(a.names_of(tag("BARRIERS_4014")), vec!["BARRIERS_4014"]);
        let free = a.on(None, false);
        assert_eq!(free, On::none());
        assert!(free.stands(0) && !free.stands(tag("BARRIERS_4014")));
        // The career's barriers are no track's: a race stands none of them.
        for stage in 0..5 {
            let career = tag(&format!("BARRIERS_CAREER{stage}"));
            assert!(!on.stands(career));
        }
        assert_eq!(
            a.polygon_bits(
                hashes
                    .iter()
                    .position(|&hash| hash == bstring_hash("BARRIERS_DEMO"))
                    .map_or(255, |at| at as u8)
            ),
            None
        );
    }

    /// Region G's own: the circuit's barriers and banner carry 4705's tag,
    /// the drift track's backward banner 4708's for a backward run and its
    /// forward one 4708's for a forward run, and group 0 is static.
    #[test]
    fn region_g_keeps_its_tracks_apart() {
        let Some((bundle, g)) = region("L4RG") else {
            return;
        };
        let circuit = g.on(Some(4705), false);
        let drift = g.on(Some(4708), false);
        // XW_BarrierT_1a_00 and ZPM_4701_StartFinGraphic, BARRIERS_4705.
        let (barrier, flags) = g.instance(101, 134, 0x0010);
        assert!(barrier != 0 && flags == 0 && circuit.stands(barrier) && !drift.stands(barrier));
        let (banner, _) = g.instance(101, 545, 0x0010);
        assert!(circuit.stands(banner));
        // XW_GTBarrierI_1a_00, flags 0x70.
        assert_eq!(g.instance(101, 370, 0x0070).1, 0x0060);
        // ZPM_4708_BW_StartFinGraphic, backward only, and the forward one.
        let drift_back = g.on(Some(4708), true);
        let (backward, flags) = g.instance(101, 544, 0x0018);
        assert!(drift_back.stands(backward) && !drift.stands(backward) && flags == 0x0008);
        let (forward, flags) = g.instance(101, 548, 0x0014);
        assert!(drift.stands(forward) && !circuit.stands(forward) && flags == 0x0004);
        assert!(!drift_back.stands(forward));
        // An instance in no group, and a member drawn without its group.
        assert_eq!(g.instance(101, 0, 0x0000), (0, 0x0000));
        assert_eq!(g.instance(101, 134, 0x0000), (0, 0x0000));
        let hashes = collision_group_hashes(&bundle);
        assert_eq!(hashes.len(), 12);
        assert_eq!(g.polygon_bits(0), Some(0));
        assert_eq!(g.polygon_bits(200), None);
    }
}
