//! The shops' access tests (item 70, research note N51,
//! `tools/research-next/n51_handover_spec.json` with `n51_access_spec.json`,
//! `n51_visual_spec.json` and `n51_prices_spec.json`): whether a row of a
//! shop is offered, by the original's three wrappers and their helpers.
//! `career_locks` holds what a screen does with the answer (N39).
//!
//! - **The mode** (`0x50F0D0`): the career (`0x850078` 1) asks with 2 in
//!   the career's garage (`0x83898C` 1, the crib's Change Parts,
//!   `0x552CC0`) and 6 elsewhere; session 8 a race kind's bit (`0x850088`
//!   0 to 5: `0x20`, `0x40`, 8, `0x10`, `0x100`, `0x80`; else `0x1F8`);
//!   any other session 1.
//! - **The wrappers** return a byte, each taken branch ORed in, not a
//!   switch: bit 1 and `0x1F8` the career and cheat helpers, bits 2 and 4
//!   (`& 6`) the ownership and price helper. `0x838464`, the debug flag,
//!   answers 1 at once for the visual parts (`0x52A010`) and the packages
//!   (`0x52A110`), and for the individual performance parts (`0x52A090`)
//!   only with bit 4 in the mode.
//! - **`0x52A010(mode, slot, part, extra)`**: `0x529D60(mode, slot, part,
//!   extra)` on bit 1, `0x515500(mode, slot, part)` on `& 6`,
//!   `0x529D60(mode, slot, part, 0)` on `& 0x1F8`.
//! - **`0x52A090(mode, id, extra)`**: `0x529E30` on bit 1 and `& 0x1F8`,
//!   `0x5155A0(mode, id)` on `& 6`.
//! - **`0x52A110(mode, category, tier)`**: on bit 1 and on `& 0x1F8` the
//!   type 2 cheat of the tier (`0x579D90`) and `0x515630(4, ...)`; on `& 6`
//!   `0x515630(mode, ...)`.
//! - **`0x529D60`** (the visual parts' career test, mode and extra unread):
//!   level 0 (the part's `+5 >> 5`), the type 1 cheat of the level
//!   (`0x579D80`, its byte verbatim), and the price test of the part's
//!   category (`0x501D70`; category `0x3D` the type 7 cheat of the part's
//!   hash, `0x579DA0`, the only normalised one); then, with the current
//!   context's event done (`0x86262C +0x28`, `0x500B80`), a code 1 lane of
//!   the category's level (`0x501790`) or a level 4 part.
//! - **`0x529E30`** (the performance parts' career test): the package group
//!   holding the part id (`0x5000A0`: the `0x17C`-byte groups at
//!   `0x8383F8`, each its part records from `+0x0C`, `0x5C` bytes, the id
//!   at `+0`), its tier's type 2 cheat and the price test of its category
//!   (`0x5021C0`) at its tier.
//! - **`0x515500`** (visual): on bit 2 level 0 or owned (`0x503DB0` on the
//!   car in use's profile `+0x434`); on bit 4 the price test of its
//!   category (`0x3D` the type 7 cheat).
//! - **`0x5155A0`** (a performance part): on bit 2 the profile's bit of the
//!   id (`+0x590`, byte `id / 8`, bit `id % 8`); on bit 4 the price test of
//!   its group.
//! - **`0x515630`** (a package): on bit 2 any part id of the group of that
//!   category and tier (`0x500100`) owned; on bit 4 the price test.
//! - **The price test** (`0x515360`, its category in EAX and tier in EDI):
//!   tier 4 refused before anything; tier 0 open; category `0x44` open by
//!   the type 5 cheat of argument 3 (`0x579D60`), else on to its lane;
//!   any other category outside 1 to `0x56` open; then the category's row
//!   of `0x83845C` (40 bytes, 1-based) and the tier's lane (`0x501750`),
//!   `career_locks::lane_open`'s codes.
//! - **The car in use's profile** (`0x503680`): the profile manager's slot
//!   whose key (`+8`) is `0x863480`; none, nothing is owned.
//! - **Visual ownership** (`0x503DB0`, `0x503B10`): slots 63, 68 to 71 and
//!   73 never owned; the others a bit of the profile's block: slots 7, 9,
//!   12, 29, 30, 32 and 162 an array of their own (`+0x26C`, `+0x294`,
//!   `+0x27C`, `+0x16C`, `+0x16C`, `+0x28C`, `+0x29C`), the word the
//!   ordinal over 32 and the bit its remainder; the rest the category's
//!   word (`4 x category`) and the ordinal as the shift (its low five
//!   bits). The ordinal is the part's place in the database's enumeration
//!   for its **owner's** model and the slot (`0x61BA80` over `0x61B980`,
//!   R4's: `reward_choices::query`), the list's length if it is not in it;
//!   the owner's model is the `CarTypeInfo` record whose name hash (`+0xD0`)
//!   is the part's owner's (`0x610010`, `0x610130`, model `+0x840`), else
//!   46, the bytes after the table's 46 records hashed as its name
//!   (`0x6101E0`). Two parts of a slot whose ordinals differ by 32 share a
//!   bit, as the original's.
//!
//! What the native code would crash on (no package group for an id, a level
//! of 5 to 7) answers "refused" here, ours; the shipped data never asks.

use crate::car_parts_db::{OwnerTable, Part, PartsDatabase};
use crate::career_locks::{lane_open, Lane};

/// `0x850078`'s career session.
pub const SESSION_CAREER: u32 = 1;
/// `0x850078`'s session whose mode is the race kind's.
pub const SESSION_RACE_KINDS: u32 = 8;

/// The mode bits the career and cheat helpers answer.
pub const CAREER_BITS: u32 = 0x1F8;
/// The career's shops (`0x50F0D0`, not in the garage): ownership or price.
pub const MODE_SHOP: u32 = 6;
/// The career's garage (`0x83898C` 1): ownership alone.
pub const MODE_GARAGE: u32 = 2;

/// `0x50F0D0`: the mode a screen asks with.
pub fn screen_mode(session: u32, race_kind: u32, garage_mode: u32) -> u32 {
    match session {
        SESSION_CAREER => {
            if garage_mode == 1 {
                MODE_GARAGE
            } else {
                MODE_SHOP
            }
        }
        SESSION_RACE_KINDS => match race_kind {
            0 => 0x20,
            1 => 0x40,
            2 => 0x08,
            3 => 0x10,
            4 => 0x100,
            5 => 0x80,
            _ => CAREER_BITS,
        },
        _ => 1,
    }
}

/// `0x5021C0`'s table: a package category's (0 to 9) price category.
pub const PRICE_CATEGORY: [i32; 10] = [6, 5, 4, 1, 9, 3, 8, 2, 7, 10];

/// `0x5021C0`: 0 past the table.
pub fn price_category(package_category: u32) -> i32 {
    PRICE_CATEGORY
        .get(package_category as usize)
        .copied()
        .unwrap_or(0)
}

/// The category whose visual parts take the type 7 cheat of their hash
/// in place of the price test (`0x529D93`, `0x515554`).
pub const HASH_CHEAT_CATEGORY: i32 = 0x3D;
/// The price category the type 5 cheat of argument 3 opens (`0x515370`).
pub const CHEAT_PRICE_CATEGORY: i32 = 0x44;
/// The price table's categories: 1 to `0x56` (`0x515387`).
pub const PRICE_CATEGORIES: i32 = 0x57;

/// A package group (`0x8383F8`, `0x17C` bytes): its category (`+0`), tier
/// (`+4`) and its parts' ids (`+8` count, `0x5C`-byte records from `+0x0C`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub category: u32,
    pub tier: u32,
    pub parts: Vec<u32>,
}

/// The groups of the performance shop's packages, in the file's order.
pub fn groups(shop: &crate::car_upgrades::Shop) -> Vec<Group> {
    shop.packages
        .iter()
        .map(|package| Group {
            category: package.category as u32,
            tier: package.level as u32,
            parts: package.parts.iter().map(|part| part.id as u32).collect(),
        })
        .collect()
}

/// `0x5000A0`: the first group holding the part id.
pub fn group_of(groups: &[Group], id: u32) -> Option<&Group> {
    groups.iter().find(|group| group.parts.contains(&id))
}

/// `0x500100`: the first group of a category and tier.
pub fn group_at(groups: &[Group], category: u32, tier: u32) -> Option<&Group> {
    groups
        .iter()
        .find(|group| group.category == category && group.tier == tier)
}

/// A visual part as the helpers read it: its database index (for the
/// world's own lookups), its hash (`+0`) and its tier byte (`+5`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VisualPart {
    pub index: usize,
    pub hash: u32,
    pub tier: u8,
}

impl VisualPart {
    pub fn of(db: &PartsDatabase, index: usize) -> Option<Self> {
        let part = db.parts.get(index)?;
        Some(Self {
            index,
            hash: part.hash,
            tier: part.tier,
        })
    }

    /// The level, `+5 >> 5`.
    pub fn level(&self) -> i32 {
        i32::from(self.tier >> 5)
    }
}

/// What the helpers read of the game.
pub trait World {
    /// `0x838464`.
    fn debug(&self) -> bool;
    /// `0x576000`: the first cheat row of a type and argument, its
    /// completion byte verbatim.
    fn cheat(&self, kind: u32, argument: u32) -> u8;
    /// `0x501D70`: a visual part's category in a slot.
    fn category(&self, slot: u32, part: &VisualPart) -> i32;
    /// A price category's lane of a tier, 1 to 3 (`0x83845C`, `0x501750`);
    /// `None` with no table.
    fn lane(&self, category: i32, tier: i32) -> Option<Lane>;
    /// A code 1 lane's shop (`0x4FFE20`) reached (`0x513110`).
    fn shop_reached(&self, shop: u32) -> bool;
    /// A stage's counts: the 35 wins, the ten and the four (`0x5004D0`,
    /// `0x500520`, `0x5005A0`).
    fn counts(&self, stage: i32) -> [u32; 3];
    /// `0x503680` found the car in use's profile.
    fn profile(&self) -> bool;
    /// The profile's performance part bit (`+0x590`).
    fn perf_owned(&self, id: u32) -> bool;
    /// `0x503DB0` on the profile's `+0x434`.
    fn visual_owned(&self, slot: u32, part: &VisualPart) -> bool;
    /// The package groups (`0x8383F8`).
    fn groups(&self) -> &[Group];
    /// `0x500B80` of the current context's event (`0x86262C +0x28`).
    fn context_event_done(&self) -> bool;
    /// `0x515360`; the packet's machine answers for it in its tests.
    fn price(&self, category: i32, tier: i32) -> u8 {
        price_test(self, category, tier)
    }
}

/// `0x576000`'s wrappers.
fn cheat_visual<W: World + ?Sized>(w: &W, level: i32) -> u8 {
    w.cheat(1, level as u32)
}

fn cheat_performance<W: World + ?Sized>(w: &W, tier: u32) -> u8 {
    w.cheat(2, tier)
}

fn cheat_hash<W: World + ?Sized>(w: &W, hash: u32) -> u8 {
    u8::from(w.cheat(7, hash) != 0)
}

fn cheat_cash<W: World + ?Sized>(w: &W) -> bool {
    w.cheat(5, 3) != 0
}

/// `0x52A1A0(mode, category, tier)`: the debug flag answers 1; else the
/// price test of the category at the tier (`0x515360`, category in EAX,
/// tier in EDI) for mode bit 0 (1), for bits 1 and 2 only when bit 2 (4)
/// is set (`0x52A1DA`: `test bl, 4`), and for bits 3 to 8 (`0x1F8`). So a
/// career shop (mode 6) asks the price test and the crib's Change Parts
/// (mode 2) is always locked.
pub fn unlock<W: World + ?Sized>(w: &W, mode: u32, category: i32, tier: i32) -> u8 {
    if w.debug() {
        return 1;
    }
    if mode & 1 != 0 || mode & 4 != 0 || mode & 0x1F8 != 0 {
        price_test(w, category, tier)
    } else {
        0
    }
}

/// `0x52A1A0(mode, category, 3)`, the Carbon Fiber row's conversions
/// (`tools/research-carbon/REPORT.md` 1).
pub fn conversion<W: World + ?Sized>(w: &W, mode: u32, category: i32) -> u8 {
    unlock(w, mode, category, 3)
}

/// `0x515360`: the price test of a category at a tier.
pub fn price_test<W: World + ?Sized>(w: &W, category: i32, tier: i32) -> u8 {
    if tier == 4 {
        return 0;
    }
    if tier == 0 {
        return 1;
    }
    if category == CHEAT_PRICE_CATEGORY {
        if cheat_cash(w) {
            return 1;
        }
    } else if category <= 0 || category >= PRICE_CATEGORIES {
        return 1;
    }
    if !(1..=3).contains(&tier) {
        // `0x501750` returns no lane and `0x5153A7` reads through it (ours).
        return 0;
    }
    let Some(lane) = w.lane(category, tier) else {
        // No table: `0x51539D`.
        return 1;
    };
    let counts = lane.stage().map_or([0; 3], |stage| w.counts(stage));
    let reached = lane.code == 1 && w.shop_reached(lane.parameter);
    u8::from(lane_open(&lane, counts, reached))
}

/// The status screen's Parts Unlocked (`0x528A60`, `0x515470` over
/// `0x5017F0`): of the price table's lanes whose code is 1 to 4 (a shop
/// reached or a stage's count), the share the price test opens
/// (`0x515360`, mode 4 pushed, the row's item in EAX and the lane's tier
/// byte `+5` in EDI, which is 1, 2 and 3 in every row), divided as floats;
/// 0 with no such lane.
pub fn parts_unlocked<W: World + ?Sized>(w: &W, rows: &[(u32, [(usize, Lane); 3])]) -> f32 {
    let mut gated = 0u32;
    let mut open = 0u32;
    for (item, lanes) in rows {
        for (tier, (_, lane)) in (1i32..).zip(lanes) {
            if !(1..=4).contains(&lane.code) {
                continue;
            }
            gated += 1;
            if price_test(w, *item as i32, tier) != 0 {
                open += 1;
            }
        }
    }
    if gated == 0 {
        0.0
    } else {
        open as f32 / gated as f32
    }
}

/// `0x501790`: the category's lane of a level is code 1.
pub fn code1_lane<W: World + ?Sized>(w: &W, category: i32, level: i32) -> bool {
    category > 0
        && category < PRICE_CATEGORIES
        && (1..=3).contains(&level)
        && w.lane(category, level).is_some_and(|lane| lane.code == 1)
}

/// `0x529D60`: a visual part's career and cheat test.
pub fn visual_career<W: World + ?Sized>(w: &W, slot: u32, part: &VisualPart) -> u8 {
    let level = part.level();
    let mut access = u8::from(level == 0) | cheat_visual(w, level);
    let category = w.category(slot, part);
    access |= if category == HASH_CHEAT_CATEGORY {
        cheat_hash(w, part.hash)
    } else {
        w.price(category, level)
    };
    let done = w.context_event_done();
    if code1_lane(w, w.category(slot, part), level) && done {
        access |= 1;
    }
    if done && level == 4 {
        access |= 1;
    }
    access
}

/// `0x529E30`: a performance part's career and cheat test.
pub fn performance_career<W: World + ?Sized>(w: &W, id: u32) -> u8 {
    // No group: the native reads through null (ours).
    let Some(group) = group_of(w.groups(), id) else {
        return 0;
    };
    let cheat = cheat_performance(w, group.tier);
    w.price(price_category(group.category), group.tier as i32) | cheat
}

/// `0x515500`: a visual part owned, or its price.
pub fn visual_owned_or_price<W: World + ?Sized>(
    w: &W,
    mode: u32,
    slot: u32,
    part: &VisualPart,
) -> u8 {
    let mut access = 0u8;
    if mode & 2 != 0 {
        access = u8::from(part.tier & 0xE0 == 0);
        if w.profile() {
            access |= u8::from(w.visual_owned(slot, part));
        }
    }
    if mode & 4 != 0 {
        let category = w.category(slot, part);
        if category == HASH_CHEAT_CATEGORY {
            return access | cheat_hash(w, part.hash);
        }
        access |= w.price(category, part.level());
    }
    access
}

/// `0x5155A0`: a performance part owned, or its group's price.
pub fn performance_owned_or_price<W: World + ?Sized>(w: &W, mode: u32, id: u32) -> u8 {
    let mut access = 0u8;
    if mode & 2 != 0 && w.profile() {
        access = u8::from(w.perf_owned(id));
    }
    if mode & 4 != 0 {
        // No group: the native reads through null (ours).
        let open = group_of(w.groups(), id).map_or(0, |group| {
            w.price(price_category(group.category), group.tier as i32)
        });
        access |= open;
    }
    access
}

/// `0x515630`: a package's part owned, or its price.
pub fn package_owned_or_price<W: World + ?Sized>(w: &W, mode: u32, category: u32, tier: u32) -> u8 {
    let mut access = 0u8;
    if mode & 2 != 0 && w.profile() {
        // No group: the native reads through null (ours).
        access = u8::from(
            group_at(w.groups(), category, tier)
                .is_some_and(|group| group.parts.iter().any(|&id| w.perf_owned(id))),
        );
    }
    if mode & 4 != 0 {
        access |= w.price(price_category(category), tier as i32);
    }
    access
}

/// `0x52A010`'s branches over its two helpers: `career(extra)` is
/// `0x529D60`, `owned()` `0x515500`.
pub fn visual_wrapper(
    debug: bool,
    mode: u32,
    extra: u32,
    mut career: impl FnMut(u32) -> u8,
    mut owned: impl FnMut() -> u8,
) -> u8 {
    if debug {
        return 1;
    }
    let mut access = 0u8;
    if mode & 1 != 0 {
        access = career(extra);
    }
    if mode & 6 != 0 {
        access |= owned();
    }
    if mode & CAREER_BITS != 0 {
        access |= career(0);
    }
    access
}

/// `0x52A090`'s branches: `career()` is `0x529E30`, `owned()` `0x5155A0`.
pub fn performance_wrapper(
    debug: bool,
    mode: u32,
    mut career: impl FnMut() -> u8,
    mut owned: impl FnMut() -> u8,
) -> u8 {
    if mode & 4 != 0 && debug {
        return 1;
    }
    let mut access = 0u8;
    if mode & 1 != 0 {
        access = career();
    }
    if mode & 6 != 0 {
        access |= owned();
    }
    if mode & CAREER_BITS != 0 {
        access |= career();
    }
    access
}

/// `0x52A110`'s branches: `cheat()` is `0x579D90` of the tier, `access(m)`
/// `0x515630(m, ...)`.
pub fn package_wrapper(
    debug: bool,
    mode: u32,
    mut cheat: impl FnMut() -> u8,
    mut access: impl FnMut(u32) -> u8,
) -> u8 {
    if debug {
        return 1;
    }
    let mut out = 0u8;
    if mode & 1 != 0 {
        let cheated = cheat();
        out = access(4) | cheated;
    }
    if mode & 6 != 0 {
        out |= access(mode);
    }
    if mode & CAREER_BITS != 0 {
        let cheated = cheat();
        out |= access(4) | cheated;
    }
    out
}

/// `0x52A010`: a visual part offered.
pub fn visual<W: World + ?Sized>(w: &W, mode: u32, slot: u32, part: &VisualPart, extra: u32) -> u8 {
    visual_wrapper(
        w.debug(),
        mode,
        extra,
        |_| visual_career(w, slot, part),
        || visual_owned_or_price(w, mode, slot, part),
    )
}

/// `0x52A090`: an individual performance part offered.
pub fn performance<W: World + ?Sized>(w: &W, mode: u32, id: u32) -> u8 {
    performance_wrapper(
        w.debug(),
        mode,
        || performance_career(w, id),
        || performance_owned_or_price(w, mode, id),
    )
}

/// `0x52A110`: a package (category 0 to 9, tier 1 to 3) offered.
pub fn package<W: World + ?Sized>(w: &W, mode: u32, category: u32, tier: u32) -> u8 {
    package_wrapper(
        w.debug(),
        mode,
        || cheat_performance(w, tier),
        |m| package_owned_or_price(w, m, category, tier),
    )
}

/// `0x530400`: a performance category's row in the category list is
/// locked when no package tier from 1 below `tiers + 1` is offered (three
/// tiers, two at Megalow's shop, whose `+0x38` is `0x7FC8D0D0`).
pub fn category_row_locked<W: World + ?Sized>(
    w: &W,
    mode: u32,
    category: u32,
    megalow: bool,
) -> bool {
    let tiers = if megalow { 2 } else { 3 };
    !(1..=tiers).any(|tier| package(w, mode, category, tier) != 0)
}

/// The Car Specialties shop's row on the career (`0x52FF60`): its slot's
/// first part (`0x61BA30`) by its price alone (`0x515500(4, ...)`); other
/// sessions take `0x529D60` or a race kind's `0x52A010`, which the port has
/// no session for.
pub fn specialty_row_open<W: World + ?Sized>(w: &W, slot: u32, first: Option<&VisualPart>) -> bool {
    if w.debug() {
        return true;
    }
    first.is_some_and(|part| visual_owned_or_price(w, 4, slot, part) != 0)
}

/// `0x539D00`'s gates on the Car Specialties rows, by car slot: the purge
/// (`0xA2`) a nitrous package of tier 1 or 2 offered, `0x9B` the engine's
/// Extreme; `None` for a row with no gate. `0x9D`'s (a level 3 part of slot
/// `0x22` by `0x50ED20`) has no row in the port and is not asked.
pub fn specialty_gate<W: World + ?Sized>(w: &W, mode: u32, slot: u32) -> Option<bool> {
    match slot {
        0xA2 => Some((1..=2).any(|tier| package(w, mode, 2, tier) != 0)),
        0x9B => Some(package(w, mode, 3, 3) != 0),
        _ => None,
    }
}

/// The career's answers in the port (ours where the port keeps the state
/// another way): the price rows, packages and cheat rows out of the data
/// (no cheat is ever typed in the port, so no completion byte is set); the
/// code 1 lanes' shops tested on the career's stage with its races won
/// done and the shops found (`CareerShops::state`); the stage counts
/// from the career's blocks; the profile the garage's car in use, owning
/// what the save says it owns. The current context's event (`0x86262C`)
/// is never done: only the modes the career does not ask with read it.
pub struct CareerShops<'a> {
    pub mode: u32,
    pub rows: &'a [(u32, [(usize, Lane); 3])],
    pub groups: &'a [Group],
    pub cheats: &'a [crate::cheat_flow::Row],
    pub shops: &'a [crate::career::ShopRow],
    pub state: crate::career::State,
    pub career: Option<&'a crate::career_progress::Career>,
    pub profile: bool,
    pub owned_perf: &'a [u8],
    pub owned: &'a [u32],
    pub catalog: Option<&'a Catalog<'a>>,
    /// The bits each slot's owned parts set, as asked.
    owned_bits: std::cell::RefCell<std::collections::HashMap<u32, Vec<(i64, u32)>>>,
}

impl<'a> CareerShops<'a> {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        mode: u32,
        rows: &'a [(u32, [(usize, Lane); 3])],
        groups: &'a [Group],
        cheats: &'a [crate::cheat_flow::Row],
        shops: &'a [crate::career::ShopRow],
        state: crate::career::State,
        career: Option<&'a crate::career_progress::Career>,
        profile: bool,
        owned_perf: &'a [u8],
        owned: &'a [u32],
        catalog: Option<&'a Catalog<'a>>,
    ) -> Self {
        Self {
            mode,
            rows,
            groups,
            cheats,
            shops,
            state,
            career,
            profile,
            owned_perf,
            owned,
            catalog,
            owned_bits: Default::default(),
        }
    }

    /// The state the code 1 lanes' shops are tested on (`0x513110`): the
    /// stage and the races won done (kind 0); the shops found
    /// (`career::discover`, kind 1), so a shop that must be found is
    /// reached once it is and the career has its stage and its condition.
    pub fn state(stage: i32, won: &[u32], found: &[u32]) -> crate::career::State {
        crate::career::State {
            stage,
            entries: won
                .iter()
                .map(|&hash| crate::career::Entry {
                    hash,
                    kind: 0,
                    state: 1,
                })
                .chain(crate::career::found_entries(found))
                .collect(),
            ..crate::career::State::default()
        }
    }

    /// The database part a list's row names: the hash in the slot's
    /// database type (`car_rating::DB_SLOT`).
    pub fn visual_part(&self, slot: u32, hash: u32) -> Option<VisualPart> {
        let db = self.catalog?.db;
        let db_slot = *crate::car_rating::DB_SLOT.get(slot as usize)?;
        let index = db
            .parts
            .iter()
            .position(|part| part.hash == hash && part.slot == db_slot)?;
        VisualPart::of(db, index)
    }

    /// `0x52A010(mode, slot, part, 0)` for a row's part; one the database
    /// does not hold is offered (ours).
    pub fn visual_offered(&self, slot: u32, hash: u32) -> bool {
        self.visual_part(slot, hash)
            .is_none_or(|part| visual(self, self.mode, slot, &part, 0) != 0)
    }

    /// `0x52A090(mode, id)`.
    pub fn part_offered(&self, id: usize) -> bool {
        performance(self, self.mode, id as u32) != 0
    }

    /// `0x52A1A0(mode, category, 3)` for a carbon fibre conversion's row
    /// (85 the kit, 86 the trunk; item 212).
    pub fn conversion_offered(&self, category: u32) -> bool {
        conversion(self, self.mode, category as i32) != 0
    }

    /// `0x52A110(mode, category, tier)`.
    pub fn package_offered(&self, category: usize, tier: usize) -> bool {
        package(self, self.mode, category as u32, tier as u32) != 0
    }

    /// A count of the car model's parts of a slot (`0x61BA30`) the career
    /// offers (`0x52A010`), stopped at `most` as `0x539C20` stops at the
    /// Rims row's second; `None` without the catalogue.
    pub fn offered_up_to(&self, model: u32, slot: u32, most: usize) -> Option<usize> {
        let catalog = self.catalog?;
        Some(
            catalog
                .enumeration(model, slot)
                .into_iter()
                .filter(|&index| {
                    VisualPart::of(catalog.db, index)
                        .is_some_and(|part| visual(self, self.mode, slot, &part, 0) != 0)
                })
                .take(most)
                .count(),
        )
    }

    /// `0x539960`'s count: the car model's parts of a slot (`0x61BA30`) the
    /// career offers; in slot 9 only the split hood (its tier index 5), in
    /// `0x1D` only the spinners (`BRAND_NAME` `SPINNER`) of the car's rim
    /// size (`OUTER_RADIUS` the record's `+0xDC`).
    pub fn admitted(&self, model: u32, slot: u32, rim_class: i8) -> usize {
        let Some(catalog) = self.catalog else {
            return 0;
        };
        let db = catalog.db;
        let spinner = crate::car_parts_db::bstring_hash("SPINNER");
        catalog
            .enumeration(model, slot)
            .into_iter()
            .filter(|&index| {
                let part = &db.parts[index];
                match slot {
                    9 => part.tier & 0x1F == 5,
                    0x1D => {
                        db.attribute(part, crate::car_parts_db::attr::OUTER_RADIUS)
                            .map(|v| v as u8 as i8)
                            == Some(rim_class)
                            && db.attribute(part, crate::car_parts_db::attr::BRAND_NAME)
                                == Some(spinner)
                    }
                    _ => true,
                }
            })
            .filter(|&index| {
                VisualPart::of(db, index)
                    .is_some_and(|part| visual(self, self.mode, slot, &part, 0) != 0)
            })
            .count()
    }

    /// `0x530940`: a Custom Gauges colour of level `level` offered,
    /// `0x52A1A0` on item `0x17` with the session's mode (`0x850078`): the
    /// career's 6, in its garage too, where the parts' own tests ask 2.
    pub fn colour_offered(&self, level: u8) -> bool {
        let mode = if self.mode == MODE_GARAGE {
            MODE_SHOP
        } else {
            self.mode
        };
        unlock(self, mode, 0x17, i32::from(level)) != 0
    }

    /// `0x539C20` in the career's garage (mode 2, the crib's Change Parts):
    /// the Body shop's Rims row locked while the first word of the car's
    /// rims array holds an owned rim. The word is the profile slot's
    /// `+0x5A0` (`0x503680`'s slot, its block at `+0x434`, the rims'
    /// array at the block's `+0x16C`); the loop at `0x539C54` means to
    /// read 0x40 words but never moves its pointer, so it reads that one
    /// 64 times and a rim at ordinal 32 or past is not seen. Without a car
    /// in use (`0x503680` none) the row is open.
    pub fn garage_rims_locked(&self) -> bool {
        let Some(catalog) = self.catalog else {
            return false;
        };
        owned_positions(catalog, RIMS_SLOT, self.owned)
            .iter()
            .any(|&(word, _)| word == RIMS_FIRST_WORD)
    }

    /// `0x539D00` on a Car Specialties row, by its car slot: locked when it
    /// admits no more than its stock (`career_locks::category_locked`) or
    /// its gate refuses.
    pub fn specialty_row_locked(&self, model: u32, slot: u32, rim_class: i8) -> bool {
        let admitted = self.admitted(model, slot, rim_class) as i32;
        crate::career_locks::category_locked(slot, admitted, specialty_gate(self, self.mode, slot))
    }
}

impl World for CareerShops<'_> {
    fn debug(&self) -> bool {
        false
    }
    fn cheat(&self, kind: u32, argument: u32) -> u8 {
        crate::cheat_flow::getter(self.cheats, kind, argument)
    }
    fn category(&self, slot: u32, part: &VisualPart) -> i32 {
        self.catalog
            .and_then(|catalog| catalog.db.parts.get(part.index).map(|p| (catalog.db, p)))
            .map_or(0, |(db, p)| {
                let view = crate::car_rating::PartView::of(db, p);
                i32::from(crate::car_rating::category(slot as usize, &view))
            })
    }
    fn lane(&self, category: i32, tier: i32) -> Option<Lane> {
        let row = self.rows.get(usize::try_from(category - 1).ok()?)?;
        Some(row.1.get(usize::try_from(tier - 1).ok()?)?.1)
    }
    fn shop_reached(&self, shop: u32) -> bool {
        self.shops
            .iter()
            .find(|row| row.hash == shop)
            .is_some_and(|row| crate::career::shop_emitted(row, &self.state))
    }
    fn counts(&self, stage: i32) -> [u32; 3] {
        self.career
            .and_then(|career| career.block(stage))
            .map_or([0; 3], |block| {
                let p = block.progress();
                [p.wins, p.ten, p.four]
            })
    }
    fn profile(&self) -> bool {
        self.profile
    }
    fn perf_owned(&self, id: u32) -> bool {
        u8::try_from(id).is_ok_and(|id| self.owned_perf.contains(&id))
    }
    fn visual_owned(&self, slot: u32, part: &VisualPart) -> bool {
        let Some(catalog) = self.catalog else {
            return false;
        };
        let mut bits = self.owned_bits.borrow_mut();
        let owned = bits
            .entry(slot)
            .or_insert_with(|| owned_positions(catalog, slot, self.owned));
        visual_owned_at(slot, catalog.position(slot, part.index), owned)
    }
    fn groups(&self) -> &[Group] {
        self.groups
    }
    fn context_event_done(&self) -> bool {
        false
    }
}

// --- Visual ownership (`0x503DB0`, `0x503B10`) -----------------------------

/// The slots never owned (`0x503E04`'s dispatch to `0x503DCA`).
pub const UNOWNED_SLOTS: [u32; 6] = [63, 68, 69, 70, 71, 73];

/// The slots with an array of their own in the block (`0x503CAC`'s
/// dispatch): the array's byte offset.
pub const SLOT_ARRAYS: [(u32, u32); 7] = [
    (7, 0x26C),
    (9, 0x294),
    (12, 0x27C),
    (29, 0x16C),
    (30, 0x16C),
    (32, 0x28C),
    (162, 0x29C),
];

/// The front rims' car slot, whose ownership array (`SLOT_ARRAYS`) the
/// garage's Rims row reads.
pub const RIMS_SLOT: u32 = 29;

/// The block offset of the rims array's first word (`0x539C4C`'s
/// `+0x5A0` on the profile slot, less the block's `+0x434`).
pub const RIMS_FIRST_WORD: i64 = 0x16C;

/// The model a part of no car's owner takes (`0x610130`'s fallback).
pub const FALLBACK_MODEL: u32 = 0x2E;

/// `0x503B10`: the byte offset of a part's word in the block and its shift
/// (masked to five bits where it is used).
pub fn mask_position(slot: u32, category: i32, ordinal: u32) -> (i64, u32) {
    match SLOT_ARRAYS.iter().find(|(s, _)| *s == slot) {
        Some(&(_, base)) => (i64::from(base) + 4 * i64::from(ordinal / 32), ordinal % 32),
        None => (4 * i64::from(category), ordinal),
    }
}

/// `0x503DB0`'s first test.
pub fn ownable(slot: u32) -> bool {
    !UNOWNED_SLOTS.contains(&slot)
}

/// What `0x503B10` reads: the parts database, the owners of each slot
/// (`0x61B980`) and the `CarTypeInfo` records' name hashes and models.
pub struct Catalog<'a> {
    pub db: &'a PartsDatabase,
    pub owners: &'a OwnerTable,
    /// Each record's `+0xD0` and `+0x840`.
    pub models: Vec<(u32, u32)>,
    /// The name hash of the record past the table (`0x6101E0` on model 46).
    pub fallback: u32,
    /// The enumerations asked so far, by model and slot.
    cache: std::cell::RefCell<std::collections::HashMap<(u32, u32), Vec<usize>>>,
}

impl<'a> Catalog<'a> {
    /// The records out of `GLOBALB.BUN`: as many as the table holds (46),
    /// and the bytes after them up to a NUL hashed for model 46.
    pub fn new(db: &'a PartsDatabase, owners: &'a OwnerTable, globalb: &[u8]) -> Option<Self> {
        let (base, count) = crate::car_suspension::car_table(globalb)?;
        let stride = crate::car_suspension::RECORD_STRIDE;
        let word = |at: usize| -> Option<u32> {
            Some(u32::from_le_bytes(
                globalb.get(at..at + 4)?.try_into().ok()?,
            ))
        };
        let models = (0..count)
            .map(|i| {
                Some((
                    word(base + i * stride + 0xD0)?,
                    word(base + i * stride + 0x840)?,
                ))
            })
            .collect::<Option<Vec<_>>>()?;
        let tail = base + count * stride;
        let end = globalb.get(tail..)?.iter().position(|&b| b == 0)? + tail;
        let fallback = bstring_hash_bytes(&globalb[tail..end]);
        Some(Self {
            db,
            owners,
            models,
            fallback,
            cache: Default::default(),
        })
    }

    /// `0x610010`, `0x610130`: the model of the part's owner.
    pub fn owner_model(&self, part: &Part) -> u32 {
        self.db
            .owner_hash(part)
            .and_then(|owner| self.models.iter().find(|(hash, _)| *hash == owner))
            .map_or(FALLBACK_MODEL, |&(_, model)| model)
    }

    /// A car's model by its name (`CarTypeInfo` `+0xD0` the name's hash).
    pub fn model_of(&self, car: &str) -> Option<u32> {
        let hash = crate::car_parts_db::bstring_hash(car);
        self.models
            .iter()
            .find(|(each, _)| *each == hash)
            .map(|&(_, model)| model)
    }

    /// The name hash the owner table is searched with for a model.
    pub fn model_hash(&self, model: u32) -> u32 {
        self.models
            .get(model as usize)
            .map_or(self.fallback, |&(hash, _)| hash)
    }

    /// `0x61B980` at any level: a model's parts of a slot, by database
    /// index (R4's `reward_choices::query`).
    pub fn enumeration(&self, model: u32, slot: u32) -> Vec<usize> {
        self.cache
            .borrow_mut()
            .entry((model, slot))
            .or_insert_with(|| {
                crate::reward_choices::query_hash(
                    self.db,
                    self.owners,
                    self.model_hash(model),
                    slot,
                    -1,
                )
            })
            .clone()
    }

    /// `0x61BA80`: the part's place in its owner model's enumeration of the
    /// slot, or the enumeration's length.
    pub fn ordinal(&self, slot: u32, index: usize, model: u32) -> u32 {
        let list = self.enumeration(model, slot);
        list.iter()
            .position(|&at| at == index)
            .unwrap_or(list.len()) as u32
    }

    /// `0x503B10` for a database part in a car slot.
    pub fn position(&self, slot: u32, index: usize) -> Option<(i64, u32)> {
        let part = self.db.parts.get(index)?;
        let view = crate::car_rating::PartView::of(self.db, part);
        let category = i32::from(crate::car_rating::category(slot as usize, &view));
        let model = self.owner_model(part);
        Some(mask_position(
            slot,
            category,
            self.ordinal(slot, index, model),
        ))
    }
}

/// `bStringHash` of raw bytes.
fn bstring_hash_bytes(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0xFFFF_FFFFu32, |h, &b| {
        h.wrapping_mul(33).wrapping_add(u32::from(b))
    })
}

/// The bits a car's owned parts set in a slot (`0x503D50` sets them through
/// `0x503B10`): each owned hash's part of the slot's database type.
/// The port keeps the owned parts by hash, not the slot each was bought in,
/// so a part is taken as bought in the slot asked about (ours).
pub fn owned_positions(catalog: &Catalog, slot: u32, owned: &[u32]) -> Vec<(i64, u32)> {
    let Some(&db_slot) = crate::car_rating::DB_SLOT.get(slot as usize) else {
        return Vec::new();
    };
    owned
        .iter()
        .filter_map(|&hash| {
            let index = catalog
                .db
                .parts
                .iter()
                .position(|part| part.hash == hash && part.slot == db_slot)?;
            catalog.position(slot, index)
        })
        .map(|(word, bit)| (word, bit & 31))
        .collect()
}

/// `0x503DB0`: a part owned, by the bits its slot's owned parts set.
pub fn visual_owned_at(slot: u32, position: Option<(i64, u32)>, owned: &[(i64, u32)]) -> bool {
    ownable(slot) && position.is_some_and(|(word, bit)| owned.contains(&(word, bit & 31)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cheat_flow;

    /// `n51_access.py`'s `machine()`: one group (category 2, the tier, ids
    /// 7, 8 and 15), the profile's bits, the cheat rows, the price test's
    /// stubbed answer (`515360`), the category's (`501D70`), the visual
    /// ownership's (`503DB0`: id 7 owned), and the event and code 1 inputs.
    struct Machine {
        debug: bool,
        /// `Some` stubs `515360`.
        price: Option<u8>,
        category: i32,
        tier: u32,
        owned: Vec<u32>,
        cheats: Vec<(u32, u32, u8)>,
        done: bool,
        code1: bool,
        profile: bool,
        groups: Vec<Group>,
    }

    impl Machine {
        fn new() -> Self {
            Machine {
                debug: false,
                price: Some(0),
                category: 12,
                tier: 1,
                owned: Vec::new(),
                cheats: Vec::new(),
                done: false,
                code1: false,
                profile: true,
                groups: vec![Group {
                    category: 2,
                    tier: 1,
                    parts: vec![7, 8, 15],
                }],
            }
        }

        fn tier(mut self, tier: u32) -> Self {
            self.tier = tier;
            self.groups[0].tier = tier;
            self
        }

        fn part(&self) -> VisualPart {
            VisualPart {
                index: 0,
                hash: 0x1234_5678,
                tier: (self.tier << 5) as u8,
            }
        }
    }

    impl World for Machine {
        fn debug(&self) -> bool {
            self.debug
        }
        fn cheat(&self, kind: u32, argument: u32) -> u8 {
            self.cheats
                .iter()
                .find(|&&(k, a, _)| k == kind && a == argument)
                .map_or(0, |&(_, _, v)| v)
        }
        fn category(&self, _: u32, _: &VisualPart) -> i32 {
            self.category
        }
        fn lane(&self, category: i32, tier: i32) -> Option<Lane> {
            // Only the code at the machine's category and tier is written
            // (`T+(category-1)*40+lane+4`).
            Some(Lane {
                price: 0,
                code: u8::from(self.code1 && category == self.category && tier == self.tier as i32),
                parameter: 0,
            })
        }
        fn shop_reached(&self, _: u32) -> bool {
            false
        }
        fn counts(&self, _: i32) -> [u32; 3] {
            [0; 3]
        }
        fn profile(&self) -> bool {
            self.profile
        }
        fn perf_owned(&self, id: u32) -> bool {
            self.owned.contains(&id)
        }
        fn visual_owned(&self, _: u32, _: &VisualPart) -> bool {
            self.owned.contains(&7)
        }
        fn groups(&self) -> &[Group] {
            &self.groups
        }
        fn context_event_done(&self) -> bool {
            self.done
        }
        fn price(&self, category: i32, tier: i32) -> u8 {
            match self.price {
                Some(byte) => byte,
                None => price_test(self, category, tier),
            }
        }
    }

    /// `0x52A1A0`: a career shop (mode 6) asks the price test through
    /// bit 2, the crib's Change Parts (mode 2) is locked, and the front
    /// end's (1) and the race kinds' (`0x20`) ask it too. It read bit 4
    /// (`0x10`) for bit 2 until 2026-12-10, which locked every carbon
    /// conversion at a shop.
    #[test]
    fn the_unlock_asks_the_price_test_by_the_modes_bits() {
        let machine = Machine::new();
        for (mode, open) in [(6, 1), (4, 1), (2, 0), (1, 1), (0x20, 1), (0, 0)] {
            assert_eq!(unlock(&machine, mode, 12, 0), open, "mode {mode:#x}");
            assert_eq!(unlock(&machine, mode, 12, 4), 0, "tier 4, mode {mode:#x}");
        }
        assert_eq!(
            conversion(&machine, MODE_SHOP, 12),
            unlock(&machine, 6, 12, 3)
        );
        let debug = Machine {
            debug: true,
            ..Machine::new()
        };
        assert_eq!(unlock(&debug, 2, 12, 4), 1);
    }

    #[test]
    fn the_price_test_refuses_tier_4_first_and_opens_tier_0() {
        let mut m = Machine::new();
        m.price = None;
        assert_eq!(m.price(12, 4), 0);
        assert_eq!(m.price(12, 0), 1);
        assert_eq!(m.price(0, 1), 1);
        assert_eq!(m.price(0x57, 1), 1);
        assert_eq!(m.price(-1, 1), 1);
        // Tiers 5 to 7: the native reads through null (ours: refused).
        assert_eq!(m.price(12, 5), 0);
    }

    #[test]
    fn the_debug_flag_opens_all_but_individual_parts_outside_bit_4() {
        let mut m = Machine::new();
        m.debug = true;
        let part = m.part();
        assert_eq!(visual(&m, 1, 1, &part, 0), 1);
        assert_eq!(package(&m, 1, 2, 1), 1);
        assert_eq!(performance(&m, 4, 7), 1);
        assert_eq!(performance(&m, 6, 7), 1);
        // Mode 1 with the flag set: the career test is still asked.
        m.price = Some(0);
        assert_eq!(performance(&m, 1, 7), 0);
        m.price = Some(1);
        assert_eq!(performance(&m, 1, 7), 1);
    }

    // --- The real catalogue: prices, packages, parts --------------------

    /// GLOBALB's price rows, packages and cheat rows, with one fixture's
    /// stage counts and code 1 shops.
    struct Real<'a> {
        rows: &'a [(u32, [(usize, Lane); 3])],
        groups: &'a [Group],
        cheats: &'a [cheat_flow::Row],
        counts: [u32; 3],
        shops: Vec<(u32, bool)>,
        every_shop: bool,
    }

    impl World for Real<'_> {
        fn debug(&self) -> bool {
            false
        }
        fn cheat(&self, kind: u32, argument: u32) -> u8 {
            cheat_flow::getter(self.cheats, kind, argument)
        }
        fn category(&self, _: u32, _: &VisualPart) -> i32 {
            0
        }
        fn lane(&self, category: i32, tier: i32) -> Option<Lane> {
            let row = self.rows.get(usize::try_from(category - 1).ok()?)?;
            Some(row.1.get(usize::try_from(tier - 1).ok()?)?.1)
        }
        fn shop_reached(&self, shop: u32) -> bool {
            self.every_shop
                || self
                    .shops
                    .iter()
                    .find(|(hash, _)| *hash == shop)
                    .is_some_and(|&(_, reached)| reached)
        }
        fn counts(&self, _: i32) -> [u32; 3] {
            self.counts
        }
        fn profile(&self) -> bool {
            true
        }
        fn perf_owned(&self, _: u32) -> bool {
            false
        }
        fn visual_owned(&self, _: u32, _: &VisualPart) -> bool {
            false
        }
        fn groups(&self) -> &[Group] {
            self.groups
        }
        fn context_event_done(&self) -> bool {
            false
        }
    }

    fn globalb() -> Option<Vec<u8>> {
        std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN").ok()
    }

    /// `0x515470` over `0x5017F0`: GLOBALB's 151 gated lanes (88 a shop's,
    /// 47 a stage's wins, 11 its sponsor races, 5 its U.R.L.), none open on
    /// a new career, the 88 shops' once every shop is reached, all of them
    /// with the counts past every threshold.
    #[test]
    fn parts_unlocked_is_the_open_share_of_the_gated_lanes() {
        let Some(bytes) = globalb() else {
            return;
        };
        let rows = crate::career_locks::price_rows(&bytes);
        let cheats = cheat_flow::rows(false);
        let mut world = Real {
            rows: &rows,
            groups: &[],
            cheats: &cheats,
            counts: [0; 3],
            shops: Vec::new(),
            every_shop: false,
        };
        assert_eq!(parts_unlocked(&world, &rows), 0.0);
        world.every_shop = true;
        assert_eq!(parts_unlocked(&world, &rows), 88.0 / 151.0);
        world.counts = [35, 10, 4];
        assert_eq!(parts_unlocked(&world, &rows), 1.0);
        assert_eq!(parts_unlocked(&world, &[]), 0.0);
    }

    // --- Visual ownership ------------------------------------------------

    fn real_catalog() -> Option<(Vec<u8>, PartsDatabase, OwnerTable)> {
        let bytes = globalb()?;
        let db = PartsDatabase::parse(&bytes)?;
        let owners = OwnerTable::parse(&bytes)?;
        Some((bytes, db, owners))
    }

    /// `0x539C20` in the garage: the Rims row locks on an owned rim in
    /// the array's first word only (ordinals 0 to 31), as the loop that
    /// never moves its pointer reads it; none owned, or one past ordinal
    /// 31, leaves it open.
    #[test]
    fn the_garage_rims_row_reads_one_word() {
        let Some((bytes, db, owners)) = real_catalog() else {
            return;
        };
        let catalog = Catalog::new(&db, &owners, &bytes).unwrap();
        let db_slot = crate::car_rating::DB_SLOT[RIMS_SLOT as usize];
        let rim_at = |first: bool| {
            db.parts
                .iter()
                .enumerate()
                .filter(|(_, part)| part.slot == db_slot)
                .find(|&(index, _)| {
                    catalog
                        .position(RIMS_SLOT, index)
                        .is_some_and(|(word, _)| (word == RIMS_FIRST_WORD) == first)
                })
                .map(|(_, part)| part.hash)
                .unwrap()
        };
        let (first, later) = (rim_at(true), rim_at(false));
        let locked = |owned: &[u32]| {
            CareerShops::new(
                MODE_GARAGE,
                &[],
                &[],
                &[],
                &[],
                CareerShops::state(0, &[], &[]),
                None,
                true,
                &[],
                owned,
                Some(&catalog),
            )
            .garage_rims_locked()
        };
        assert!(locked(&[first]));
        assert!(!locked(&[later]));
        assert!(!locked(&[]));
    }

    /// The career's own answers on the shipped data: at Stage 1 the Street
    /// packages whose lanes are always open, the engine's Pro waiting on 13
    /// wins at stage 3; in the garage only what the car owns; a body part's
    /// row by its lane, and in the garage by ownership.
    #[test]
    fn the_career_offers_what_its_stage_and_garage_hold() {
        let Some((bytes, db, owners)) = real_catalog() else {
            return;
        };
        let catalog = Catalog::new(&db, &owners, &bytes).unwrap();
        let rows = crate::career_locks::price_rows(&bytes);
        let shop = crate::car_upgrades::Shop::parse(&bytes).unwrap();
        let groups = groups(&shop);
        let cheats = cheat_flow::rows(false);
        let career_catalogue = crate::career::Catalogue::parse(&bytes).unwrap();
        // Every shop found.
        let every_shop: Vec<u32> = career_catalogue.shops.iter().map(|s| s.hash).collect();
        let won = [0xDD60_E402, 0xDD60_E403];
        let stage1 = crate::career_progress::Career {
            stage: 1,
            ..Default::default()
        };
        let snyper = db.parts[8431].hash;
        let snyper_owned = [snyper];
        // The engine's Street package's first part.
        let street = group_at(&groups, 3, 1).unwrap().parts[0];
        let world = |mode: u32,
                     owned_perf: &'static [u8],
                     owned: &[u32],
                     career: &crate::career_progress::Career| {
            let shops = CareerShops::new(
                mode,
                &rows,
                &groups,
                &cheats,
                &career_catalogue.shops,
                CareerShops::state(1, &won, &every_shop),
                Some(career),
                true,
                owned_perf,
                owned,
                Some(&catalog),
            );
            (
                [(3, 1), (3, 2), (3, 3), (2, 1), (2, 2), (8, 1)]
                    .map(|(c, t)| shops.package_offered(c, t)),
                shops.part_offered(street as usize),
                shops.visual_offered(1, snyper),
                [3, 8].map(|c| category_row_locked(&shops, mode, c, false)),
                specialty_gate(&shops, mode, 0xA2),
            )
        };
        // Engine (3): Street open (code 6), Pro on 13 wins at stage 3, its
        // Extreme on 7 of the ten at stage 4; nitrous (2) Street open, Pro
        // on a win at stage 4; tires (8, price 7) Street on UC_PERF_SHOP,
        // not seen. The tires' category row is locked.
        let (packages, part, bumper, locked, purge) = world(MODE_SHOP, &[], &[], &stage1);
        assert_eq!(packages, [true, false, false, true, false, false]);
        assert!(part);
        assert!(bumper);
        assert_eq!(locked, [false, true]);
        assert_eq!(purge, Some(true));
        let mut stage3 = stage1.clone();
        stage3.stage = 3;
        for at in 0..13 {
            stage3.blocks[3].wins[at] = 0x100 + at as u32;
        }
        assert!(world(MODE_SHOP, &[], &[], &stage3).0[1]);
        // The tires' Street lane is code 1 on UC_PERF_SHOP (stage 2): open at
        // stage 3 once the shop is found (`0x512FF0`), closed before.
        let uc_perf = career_catalogue
            .shops
            .iter()
            .find(|shop| shop.name == "UC_PERF_SHOP")
            .unwrap()
            .hash;
        let tires_street = |found: &[u32]| {
            CareerShops::new(
                MODE_SHOP,
                &rows,
                &groups,
                &cheats,
                &career_catalogue.shops,
                CareerShops::state(3, &won, found),
                Some(&stage3),
                true,
                &[],
                &[],
                Some(&catalog),
            )
            .package_offered(8, 1)
        };
        assert!(tires_street(&every_shop));
        assert!(tires_street(&[uc_perf]));
        assert!(!tires_street(&[]));
        // The garage: nothing owned, nothing offered; the engine's Street
        // part owned offers its package and itself; the bumper owned.
        let (packages, part, bumper, locked, _) = world(MODE_GARAGE, &[], &[], &stage1);
        assert_eq!(packages, [false; 6]);
        assert!(!part && !bumper);
        assert_eq!(locked, [true, true]);
        let one: &'static [u8] = Box::leak(Box::new([street as u8]));
        let (packages, part, _, locked, _) = world(MODE_GARAGE, one, &[], &stage1);
        assert_eq!(packages, [true, false, false, false, false, false]);
        assert!(part);
        assert_eq!(locked, [false, true]);
        assert!(world(MODE_GARAGE, &[], &snyper_owned, &stage1).2);
    }

    /// The Car Specialties rows at Stage 1 on the 240SX: what each admits
    /// and whether it locks.
    #[test]
    fn the_specialty_rows_lock_by_what_they_admit() {
        let Some((bytes, db, owners)) = real_catalog() else {
            return;
        };
        let catalog = Catalog::new(&db, &owners, &bytes).unwrap();
        let rows = crate::career_locks::price_rows(&bytes);
        let shop = crate::car_upgrades::Shop::parse(&bytes).unwrap();
        let groups = groups(&shop);
        let cheats = cheat_flow::rows(false);
        let career_catalogue = crate::career::Catalogue::parse(&bytes).unwrap();
        // Every shop found.
        let every_shop: Vec<u32> = career_catalogue.shops.iter().map(|s| s.hash).collect();
        let won = [0xDD60_E402, 0xDD60_E403];
        let career = crate::career_progress::Career {
            stage: 1,
            ..Default::default()
        };
        let model = catalog.model_of("240SX").unwrap();
        assert_eq!(model, 3);
        let at = |mode, seen: &[u32]| {
            CareerShops::new(
                mode,
                &rows,
                &groups,
                &cheats,
                &career_catalogue.shops,
                CareerShops::state(1, &won, &every_shop),
                Some(&career),
                true,
                &[],
                &[],
                Some(&catalog),
            )
        };
        let shops = at(MODE_SHOP, &[]);
        // The gauges' colours (`0x530940`): levels 0 and 1 at Stage 1, in
        // the garage too, which asks with the career's mode 6.
        for shops in [&shops, &at(MODE_GARAGE, &[])] {
            assert_eq!(
                [0u8, 1, 2, 3].map(|level| shops.colour_offered(level)),
                [true, true, false, false]
            );
        }
        // Every row admits its stock part in a shop; the garage nothing.
        for slot in [34u32, 153, 154, 159, 161, 163] {
            assert!(shops.admitted(model, slot, 0) >= 1, "{slot}");
            assert_eq!(at(MODE_GARAGE, &[]).admitted(model, slot, 0), 1, "{slot}");
            assert!(
                at(MODE_GARAGE, &[]).specialty_row_locked(model, slot, 0),
                "{slot}"
            );
        }
        // At a shop: the stock-only rows locked (trunk audio, tint, doors),
        // neon, lights, hydraulics (CC_CAR_SPECIALTY, open once D-Day's B
        // is done), the gauges and the purge (its nitrous Street package
        // offered) open; the split hood admits none.
        let locked: Vec<(u32, bool)> = [9u32, 34, 153, 154, 159, 160, 161, 162, 163, 164]
            .into_iter()
            .map(|slot| (slot, shops.specialty_row_locked(model, slot, 0)))
            .collect();
        assert_eq!(
            locked,
            [
                (9, true),
                (34, true),
                (153, true),
                (154, false),
                (159, false),
                (160, true),
                (161, false),
                (162, false),
                (163, false),
                (164, false)
            ]
        );
    }

    /// The Body shop's rows at a shop on a new career (`0x545B50`): each
    /// slot's parts the career lists (`0x5449C0`: no carbon part, no split
    /// hood), stock alone locking a row (`0x545700`). Stage 1 opens the
    /// bumpers, skirts and lamps only; stage 2 with its shops found the
    /// spoilers and hoods too. The rims open on their second (`0x539C20`).
    #[test]
    fn the_body_shop_rows_lock_by_what_the_career_lists() {
        let Some((bytes, db, owners)) = real_catalog() else {
            return;
        };
        let catalog = Catalog::new(&db, &owners, &bytes).unwrap();
        let rows = crate::career_locks::price_rows(&bytes);
        let shop = crate::car_upgrades::Shop::parse(&bytes).unwrap();
        let groups = groups(&shop);
        let cheats = cheat_flow::rows(false);
        let career_catalogue = crate::career::Catalogue::parse(&bytes).unwrap();
        let every_shop: Vec<u32> = career_catalogue.shops.iter().map(|s| s.hash).collect();
        let won = [0xDD60_E402, 0xDD60_E403];
        let model = catalog.model_of("240SX").unwrap();
        // The original's row order: front and rear bumpers, skirts,
        // spoilers, hoods, roof scoops, head and tail lamps, mirrors,
        // exhaust tips, the wide body.
        let slots = [1u32, 2, 0xB, 0xC, 9, 7, 0xE, 0xF, 0x20, 0x10, 6];
        let locks = |stage: i32| {
            let career = crate::career_progress::Career {
                stage,
                ..Default::default()
            };
            let shops = CareerShops::new(
                MODE_SHOP,
                &rows,
                &groups,
                &cheats,
                &career_catalogue.shops,
                CareerShops::state(stage, &won, &every_shop),
                Some(&career),
                true,
                &[],
                &[],
                Some(&catalog),
            );
            let carbon = crate::car_parts_db::attr::CARBONFIBRE;
            let listed: Vec<bool> = slots
                .iter()
                .map(|&slot| {
                    let listed = catalog
                        .enumeration(model, slot)
                        .into_iter()
                        .filter(|&i| db.attribute(&db.parts[i], carbon).unwrap_or(0) == 0)
                        .filter(|&i| slot != 9 || db.parts[i].tier & 0x1F != 5)
                        .filter(|&i| {
                            VisualPart::of(&db, i)
                                .is_some_and(|p| visual(&shops, MODE_SHOP, slot, &p, 0) != 0)
                        })
                        .count();
                    crate::career_locks::body_row_locked(listed, false)
                })
                .collect();
            let rims = shops.offered_up_to(model, 0x1D, 2).unwrap();
            (listed, crate::career_locks::rims_row_locked(rims))
        };
        let (stage1, rims1) = locks(1);
        assert_eq!(
            stage1,
            [false, false, false, true, true, true, false, false, true, true, true]
        );
        assert!(!rims1);
        let (stage2, _) = locks(2);
        assert_eq!(
            stage2,
            [false, false, false, false, false, true, false, false, true, true, true]
        );
    }

    /// The rim brands at a shop on a new career (`0x546520`, `0x5463B0`):
    /// a brand locked while none of its rims in the car's size is offered
    /// (`0x539B70`), Stock never. On the 240SX (size 24) six brands open
    /// at stage 1, the SUVs' Hummer (size 34) four.
    #[test]
    fn the_rim_brands_lock_by_what_the_career_offers() {
        let Some((bytes, db, owners)) = real_catalog() else {
            return;
        };
        let catalog = Catalog::new(&db, &owners, &bytes).unwrap();
        let rows = crate::career_locks::price_rows(&bytes);
        let shop = crate::car_upgrades::Shop::parse(&bytes).unwrap();
        let groups = groups(&shop);
        let cheats = cheat_flow::rows(false);
        let career_catalogue = crate::career::Catalogue::parse(&bytes).unwrap();
        let every_shop: Vec<u32> = career_catalogue.shops.iter().map(|s| s.hash).collect();
        let won = [0xDD60_E402, 0xDD60_E403];
        let career = crate::career_progress::Career {
            stage: 1,
            ..Default::default()
        };
        let shops = CareerShops::new(
            MODE_SHOP,
            &rows,
            &groups,
            &cheats,
            &career_catalogue.shops,
            CareerShops::state(1, &won, &every_shop),
            Some(&career),
            true,
            &[],
            &[],
            Some(&catalog),
        );
        let open = |car: &str, suv: bool| -> Vec<&str> {
            let at = crate::car_suspension::find_record(&bytes, car).unwrap();
            let class = bytes[at + 0xDC];
            crate::car_rims::brands(suv)
                .iter()
                .filter(|row| {
                    let mut styles = crate::car_rims::styles(&db, row.brand, class);
                    for style in &mut styles {
                        style.rims.retain(|rim| {
                            shops.visual_offered(
                                u32::from(crate::car_rims::CAR_SLOT_FRONT),
                                rim.hash,
                            )
                        });
                    }
                    styles.retain(|style| !style.rims.is_empty());
                    !crate::car_rims::brand_locked(row.brand, styles.len())
                })
                .map(|row| row.brand)
                .collect()
        };
        assert_eq!(
            open("240SX", false),
            ["5ZIGEN", "BBS", "OZ", "NFSU", "ROTA", "WORK", "STOCK"]
        );
        assert_eq!(
            open("HUMMER", true),
            ["FOXX", "GIOVANNA", "OZ", "WELDWHEEL", "STOCK"]
        );
    }

    /// The runtime's owned set: a part bought in a slot owns its own bit,
    /// and the stock part is never in it.
    #[test]
    fn an_owned_hash_sets_its_parts_bit() {
        let Some((bytes, db, owners)) = real_catalog() else {
            return;
        };
        let catalog = Catalog::new(&db, &owners, &bytes).unwrap();
        // The Peugeot's front bumpers (slot 1).
        let list = catalog.enumeration(0, 1);
        let bought = list[3];
        let owned = owned_positions(&catalog, 1, &[db.parts[bought].hash]);
        assert_eq!(owned.len(), 1);
        assert!(visual_owned_at(1, catalog.position(1, bought), &owned));
        assert!(!visual_owned_at(1, catalog.position(1, list[4]), &owned));
        // The base paint (63) is never owned.
        assert!(!visual_owned_at(63, Some(owned[0]), &owned));
    }
}
