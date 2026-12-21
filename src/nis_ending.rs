//! The race-end scenes, `EndingNis01` to `04` (the original's kind 1 of the
//! scene selector), played under the post-race pages.
//!
//! When: the race controller's close (`0x60AAA0`) goes to its post-race
//! state (7, `0x603EB0`) for every race but an offline outrun (type 7,
//! `0x5F8490` and back to the world). Its enter (`0x603EDB`) reads the flag
//! the race's load set (`0x60A680` from `0x57F2D0`, `+0x44 = 1`): a tuning
//! test run (`0x89E7E6`) clears it when `0x4018F0` holds (a drag, the
//! race's `0x89E7D8` or `0x890108`), any other test run but the dyno's
//! (`0x89E7B0` 8, set with its track `0x1262` by `0x4FF1A3`) restarts at
//! once, and everything else clears it
//! and asks for the LOADING state of kind 5 (`+8 = 5`, `0x5F41E0(4)`, the
//! post-race state's event 4 to `0x603630(1)`). That load (`0x6038FF`) puts
//! up `PC_Loading.fng`, streams the world at the scene's line (`0x430430`,
//! `0x5D5FD0`) and, the streamer ready, picks and reads the scene
//! (`0x437200`); its update starts it once read (`0x43BAA0`: the world let
//! go with `0x4099B0`, `0x43B8E0`, the handle at the manager's `+0x28`) and
//! goes back to the post-race state, whose pages come up again over it
//! (`0x4A46E0`), the loading screen down (`0x4A9310`). The pages are down
//! for the whole load (`0x4A46B0`): [`loading_screen_up`]. Once per race
//! load: the flag is not set again until the next.
//!
//! Which: `0x437200` asks `0x436840(1, track 0x89E7A0, direction)` for one
//! of the kind's eight rows, at random off the game's generator, each row
//! let by: the track's direction filter (`0x4300F0`, the row's bit in the
//! filter's `+10` word, a track with none letting all by); `EndingNis01`,
//! the donuts, only for a rear-driven car (`0x42FED0`: the list's first
//! car's `+0x20` to `+0x1C0` over 0.8, `0x7850EC`); the players' gate
//! (`0x42FF50`);
//! and the memory gate (`0x42FF20`: under 1,600,000 bytes free in the
//! Track Streaming pool, `0x4306F0`, only `EndingNis04`).
//!
//! Where: anchored by its context (1, `0x43B000` to `0x431990(0, 0, 0)`) at
//! `0x42FC60`'s marker with its `p4` clear: the finish line of a race run to
//! one (`0x89E7B4`), else the start line, by the race's direction, a half
//! turn from the marker.
//!
//! The cars: the scene's slots from the race's cars in the list's order
//! (`0x4328B0` context 1, `0x430960`), the player's car then swapped into
//! the row's slot (`0x4307F0`: byte 6 on a `0x80` row, else byte 7), each
//! slot with a track driven by the scripted mover as the intros' until the
//! scene's start frame lets them go.
//!
//! What ends it: nothing of its own. It cannot be skipped (`0x43B460` reads
//! the intro's `+0x10`), its clock runs past its end (`0x43ABC0`), and it is
//! stopped as the post-race state is left (`0x43B640`, events 9, 10, 11,
//! 0x10, 0x15 and 0x17), the world held again (`0x409A30`). The post-race
//! update's own leaving (`0x6040BF`: once `0x435950` finds the scene past
//! its end, strictly, or no scene, `0x603630(0)` and event 10, which the
//! NONE state `0x6037C0` turns into the track switch `0x5819F0`) is the
//! dyno's alone (`0x89E7B0` 8), as is the close's state 7 without the pages
//! (`0x60AD61`): `dyno_flow`'s `DynoExit`. A drag is `0x89E7D8`; its pages
//! stay up until a row is chosen, as every race's.
//!
//! The list (`0x851044`, its count `0x85105C`): the close's records
//! (`0x60AAA0` to `0x551430` to `0x54CCA0`, the container `0x85036C`, its
//! pointers at `+0xCD8`) in the race's standing order (`+0xBD0`), a
//! drift's by its points (`0x5032F0`); not the player first. The donuts'
//! gate reads its first car's drive, the scene's slots take it in order,
//! and the no-scene fallback walks it.
//!
//! No scene (none let by, or none read): the post-race state, entered again
//! with no scene held (`0x430420`), puts the player's car on the line at
//! rest (`0x5FBD60`, the angle `0x42FC60` gives, the line's a quarter turn
//! on, the car's own height kept) and its camera after it (`0x5FA820(1)`),
//! and parks every racer the list has before the player (`0x5F6E20`: at
//! `0x8025B0`, (0, 0, -123456), out of the world); the racers after it stay
//! where they stand.
//!
//! Every car's engine plays the scene's sound control while a scene is held
//! (`0x47C490`: `0x430420`, the manager's `+0x28`, to `0x46FA30`), from its
//! start to its stop, past its end too; while it loads, the race
//! controller in its LOADING state (1), every engine idles at 1,000 and no
//! throttle.

use crate::native_math::bounded;
use crate::nis_cars::{by_role, swap, Slot, SLOTS};
use crate::nis_intro::{self, Director, Plan, Prepared};
use crate::nis_select::{EndingRow, Filter, Tables};
use crate::test_track::{Kind, Marker};
use crate::world_anim::bstring_hash;

/// The scenes in the table's order (`0x436840` case 1's rows name only
/// these four; `EndingNis05` to `07` are in the soundtrack's table,
/// `nis_audio::END_SCENES`, and in no file of `NIS/`).
pub const SCENES: [&str; 4] = ["EndingNis01", "EndingNis02", "EndingNis03", "EndingNis04"];
/// The donuts, rear drive only (`0x42FED0`, the name at `0x785D84`).
pub const DONUTS: &str = "EndingNis01";
/// The one left under the memory gate (`0x42FF20`, `0x785D90`).
pub const SMALL: &str = "EndingNis04";
/// `0x7850EC`: the rear share the donuts need, strictly over.
pub const REAR_DRIVE_OVER: f32 = 0.8;
/// `0x4306F0`: the Track Streaming pool's free bytes the larger scenes need.
pub const FREE_FLOOR: u32 = 1_600_000;
/// Ours: the free bytes the port reports to `0x42FF20`. The PC's pool is
/// 60,000 KiB (`0x79DC54`), the race's sections in it; the port keeps no
/// such pool and reads the scene's files into its own heap, so the gate
/// passes as on a PC with room.
pub const PORT_FREE: u32 = u32::MAX;
/// `0x42FF50`'s tracks refused to fewer than two local players
/// (`0x104E..=0x1053`, the downhill drifts).
pub const DOWNHILL: std::ops::RangeInclusive<i32> = 0x104E..=0x1053;
/// `0x42FF50`: a row's flags, enabled, and the first local player's own.
pub const ENABLED: u8 = 0x40;
pub const FIRST_PLAYER: u8 = 0x80;
/// The race kinds (`0x89E7B0`): a race's (`0x5322E0`, the career's and the
/// front end's), an outrun's (`0x60719E`) and the dyno's (`0x4FF1A3`, with
/// its track `0x1262`). A drag is a race of kind 1 with `0x89E7D8` set.
pub const RACE: i32 = 1;
pub const OUTRUN: i32 = 7;
pub const DYNO: i32 = 8;
/// `0x8025B0`: where `0x5F6E20` parks a car, out of the world.
pub const PARKED: [f32; 3] = [0.0, 0.0, -123_456.0];
/// `0x42FC60`: the line's angle word plus a quarter turn is the way the race
/// runs, the angle the car is put at (`0x42FCD8`).
pub const QUARTER: u16 = 0x4000;

/// The package the race controller's LOADING state puts up
/// (`0x790734`). For a race-end scene it is that state's kind 5 (`+8`,
/// [`LOADING_KIND`]): the post-race state's leave takes its pages down
/// (`0x4A46B0`), the LOADING enter pushes this package when it is not up
/// already (`0x6039A9`) and streams the world at the scene's line
/// (`0x430430`), its update picks and reads the scene once the streamer is
/// ready (`0x437200`) and starts it (`0x43BAA0`) until `0x827EA4` clears,
/// then `0x603630(7)`: the post-race state again, its pages pushed back
/// (`0x4A46E0`), and the LOADING leave pops this package (`0x4A9310`). A
/// load that finds no scene comes back the same way, to the fallback.
pub const LOADING_PACKAGE: &str = "PC_Loading.fng";
/// The LOADING state's kind for a race-end scene (`0x6039B6`).
pub const LOADING_KIND: u32 = 5;

/// Whether the race-end scene's loading screen is up over the race, the
/// post-race pages down under it: while the scene loads
/// (`nis_intro::Director::loading`) and the pages it took down are still
/// the race's (no Restart or exit has dropped them).
pub fn loading_screen_up(scene_loading: bool, pages: bool) -> bool {
    scene_loading && pages
}

/// `0x60AAA0` and `0x603EDB`: whether a finished race asks for its ending.
/// `kind` is `0x89E7B0`, `test_run` `0x89E7E6`, `drag` `0x4018F0` (the
/// race's `0x89E7D8` or `0x890108`).
pub fn wanted(kind: i32, test_run: bool, drag: bool) -> bool {
    if kind == OUTRUN {
        // Offline, `0x5F8490`: back to the world, no post-race state.
        return false;
    }
    // A drag test run's results stay up (`0x603F0D`).
    if test_run && drag {
        return false;
    }
    // Any other test run but the dyno's starts again (`0x603F38`).
    !(test_run && kind != DYNO)
}

/// The no-scene fallback (`0x603FB4` to `0x604072`), walking the list in
/// its order: the racers met before the player's car are parked
/// (`0x5F6E20`); at the player's (`+0x14`'s `+4` 1, a human's) it is put on
/// the line and the walk ends. A list with no player parks every racer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fallback {
    /// The race cars parked, by their race index (1 the first opponent).
    pub parked: Vec<usize>,
    /// The player's car put on the line.
    pub placed: bool,
}

/// `0x603FB4`'s walk of `order`, the list's race cars (0 the player's).
pub fn fallback(order: &[usize]) -> Fallback {
    let mut parked = Vec::new();
    for &car in order {
        if car == 0 {
            return Fallback {
                parked,
                placed: true,
            };
        }
        parked.push(car);
    }
    Fallback {
        parked,
        placed: false,
    }
}

/// The player's car's place on the line (`0x42FC60` to `0x5FBD60`): the
/// marker's x and y, the car's own height (`0x42FC60` writes no z), and the
/// line's angle word a quarter turn on.
pub fn fallback_pose(line: ([f32; 3], u16)) -> ([f32; 2], u16) {
    ([line.0[0], line.0[1]], line.1.wrapping_add(QUARTER))
}

/// `0x431DF0`'s players' flags as `0x42FF50` reads them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Players {
    /// `+0x1C`, a network session (`0x5F00F0`): never in the port.
    pub online: bool,
    /// `+0x1D`: online, the player human and its `+0x900` clear.
    pub online_first: bool,
    /// `+0x1E`, `+0x1F`: offline, a local human player of index 0, of 1.
    pub first: bool,
    pub second: bool,
    /// `0x8900BC`.
    pub local: u32,
}

impl Players {
    /// The port's one offline player, index 0.
    pub const PORT: Players = Players {
        online: false,
        online_first: false,
        first: true,
        second: false,
        local: 1,
    };
}

/// `0x42FF50`: whether `flags` fits the players on `track`.
pub fn players_permit(flags: u8, players: &Players, track: i32) -> bool {
    if flags & ENABLED == 0 {
        return false;
    }
    let own = flags & FIRST_PLAYER != 0;
    if players.online {
        return if players.online_first { own } else { !own };
    }
    if players.local != 2 && DOWNHILL.contains(&track) {
        return false;
    }
    if players.first || players.second {
        own
    } else {
        !own
    }
}

/// `0x42FED0`: the donuts only for a rear-driven car.
pub fn drive_permits(hash: u32, rear_share: f32) -> bool {
    hash != bstring_hash(DONUTS) || rear_share > REAR_DRIVE_OVER
}

/// `0x42FF20`: with too little free, `EndingNis04` alone.
pub fn memory_permits(hash: u32, free: u32) -> bool {
    free >= FREE_FLOOR || hash == bstring_hash(SMALL)
}

/// `0x4300F0`: the direction's filter row of `track` lets `row` by; a track
/// with none lets every one.
pub fn track_permits(filters: &[Filter], row: usize, track: i32) -> bool {
    filters
        .iter()
        .find(|filter| i32::from(filter.track) == track)
        .is_none_or(|filter| u32::from(filter.ending_mask) & (1u32 << (row & 31)) != 0)
}

/// What the race tells `0x436840` case 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Request {
    pub track: i32,
    pub backward: bool,
    /// The list's first car's rear share (`0x42FEE9`: `0x851044`'s first,
    /// its car's `+0x20` to `+0x1C0`): the race's winner's, the player's
    /// only when it won.
    pub rear_share: f32,
    /// `0x43E8E0(1)`.
    pub free: u32,
    pub players: Players,
    pub seed: u32,
}

/// The pick (`0x436840`'s outputs: hash, camera, kind 2, row).
#[derive(Clone, Debug, PartialEq)]
pub struct Pick {
    pub row: EndingRow,
    pub candidates: Vec<usize>,
    pub seed: u32,
}

/// `0x436840` case 1 (no debug override, not the dyno's track): the rows
/// every gate lets by, one at random.
pub fn select(tables: &Tables, request: &Request) -> Option<Pick> {
    // `0x437200`: direction 0 forward (`param3` 1), the filter's forward
    // table for `param3 == 1` (`0x4300F0`'s third argument).
    let filters = if request.backward {
        &tables.backward
    } else {
        &tables.forward
    };
    let candidates: Vec<usize> = tables
        .ending
        .iter()
        .filter(|row| {
            track_permits(filters, row.index, request.track)
                && drive_permits(row.hash, request.rear_share)
                && players_permit(row.flags, &request.players, request.track)
                && memory_permits(row.hash, request.free)
        })
        .map(|row| row.index)
        .collect();
    if candidates.is_empty() {
        return None;
    }
    let (seed, pick) = bounded(request.seed, candidates.len() as u32);
    Some(Pick {
        row: tables.ending[candidates[pick as usize]],
        candidates,
        seed,
    })
}

/// The scene's slot (one-based) the first local player's car goes to
/// (`0x4328B0`'s one-player branch, `0x4307F0`).
pub fn player_slot(row: &EndingRow) -> u8 {
    if row.flags & FIRST_PLAYER != 0 {
        row.slot_flagged
    } else {
        row.slot_other
    }
}

/// Each race car's slot plus one in the list's order (`0x430960`: slot `i`
/// the car of the list's `i`th), before the player's swap; `order` the
/// list's race cars (0 the player's), `cars` the race's. A car in no slot
/// is 0.
pub fn listed(order: &[usize], cars: usize) -> Vec<i8> {
    let mut out = vec![0i8; cars];
    for (at, &car) in order.iter().enumerate().take(SLOTS) {
        if let Some(role) = out.get_mut(car) {
            *role = at as i8 + 1;
        }
    }
    out
}

/// Each race car's scene slot plus one (the director's roles), the player
/// first: the cars in the list's order (`0x430960`), then the player's car
/// swapped into its row's slot (`0x4307F0`). A car in no slot is 0.
pub fn roles(order: &[usize], cars: usize, row: &EndingRow) -> Vec<i8> {
    let empty = Slot {
        previous_xy: [0.0; 2],
        count: 0,
        car: -1,
    };
    let mut slots = by_role(&[empty; SLOTS], &listed(order, cars));
    if let Some(swapped) = swap(&slots, 0, usize::from(player_slot(row))) {
        slots = swapped;
    }
    let mut out = vec![0i8; cars];
    for (slot, held) in slots.iter().enumerate() {
        if let Some(role) = usize::try_from(held.car).ok().and_then(|c| out.get_mut(c)) {
            *role = slot as i8 + 1;
        }
    }
    out
}

/// The scene's line (`0x42FC60` with `p4` clear, the names `0x430430`
/// streams at): the finish line of a race run to one, else the start
/// line, by the direction; its place and angle word.
pub fn line(
    markers: &[Marker],
    track: u32,
    backward: bool,
    sprint: bool,
) -> Option<([f32; 3], u16)> {
    let wanted = match (backward, sprint) {
        (false, false) => Kind::ForwardStartLine,
        (false, true) => Kind::ForwardFinishLine,
        (true, false) => Kind::BackwardStartLine,
        (true, true) => Kind::BackwardFinishLine,
    };
    markers
        .iter()
        .find(|marker| marker.track == track && marker.kind == wanted)
        .map(|marker| {
            let word = (marker.angle / std::f32::consts::TAU * 65_536.0).round() as i64;
            (marker.position, (word & 0xFFFF) as u16)
        })
}

/// The pick's plan: its number (1 to 4), camera, files and the slots of
/// the race's cars, `order` the list's (0 the player's).
pub fn plan(tables: &Tables, request: &Request, order: &[usize]) -> Result<Plan, String> {
    let pick = select(tables, request).ok_or_else(|| {
        format!(
            "no ending: track {} ({}), rear share {:.2}, none of the {} rows let by",
            request.track,
            if request.backward {
                "backward"
            } else {
                "forward"
            },
            request.rear_share,
            tables.ending.len()
        )
    })?;
    let hash = pick.row.hash;
    let scene = SCENES
        .iter()
        .position(|name| bstring_hash(name) == hash)
        .ok_or_else(|| format!("ending {hash:#010X} is none of the four"))?;
    let bundle = tables
        .files(hash)
        .ok_or_else(|| format!("{} is not in the scene index", SCENES[scene]))?
        .iter()
        .find(|file| file.contains("BundleB"))
        .ok_or_else(|| format!("{} has no bundle", SCENES[scene]))?
        .replace('\\', "/");
    Ok(Plan {
        hash,
        scene: scene as u32 + 1,
        camera: u32::from(pick.row.camera),
        row: pick.row.index,
        candidates: pick.candidates,
        sidecar: bundle.replace("_BundleB.bun", "_EvtTrk.txt"),
        bundle,
        camera_for: None,
        roles: Some(roles(order, order.len(), &pick.row)),
    })
}

/// The scene's name by its plan's number.
pub fn name(scene: u32) -> Option<&'static str> {
    SCENES.get((scene as usize).checked_sub(1)?).copied()
}

/// The whole of the load, on its thread: the index, the pick, the files.
pub fn prepare(root: &str, request: &Request, order: &[usize]) -> Result<Prepared, String> {
    let started = std::time::Instant::now();
    let tables = Tables::read(&format!("{root}/{}", nis_intro::COMMON_FILE))?;
    let plan = plan(&tables, request, order)?;
    let loaded = nis_intro::load(root, &plan)?;
    Ok(Prepared {
        plan,
        loaded,
        millis: started.elapsed().as_secs_f32() * 1000.0,
    })
}

/// Starts the pick and the load on a thread of its own (`place` first on
/// it) for the race's cars in the list's `order` (0 the player's), on
/// `line`; the slots come with the pick (`Plan::roles`).
pub fn begin(
    root: String,
    request: Request,
    order: Vec<usize>,
    line: ([f32; 3], u16),
    place: impl FnOnce() + Send + 'static,
) -> Director {
    let roles = listed(&order, order.len());
    Director::begin_ending(roles, line, move || {
        place();
        prepare(&root, &request, &order)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nis_bundle::game_file;

    fn tables() -> Option<Tables> {
        Tables::read(&game_file(nis_intro::COMMON_FILE)?).ok()
    }

    /// The slots in the list's order, the standings at the close: the
    /// winner first, the player swapped into its row's slot after.
    #[test]
    fn the_slots_follow_the_standings() {
        let own = EndingRow {
            index: 0,
            hash: bstring_hash("EndingNis01"),
            camera: 2,
            flags: 0xC0,
            slot_flagged: 1,
            slot_other: 2,
        };
        // Racer 2 won, the player second, racer 1 third.
        assert_eq!(listed(&[2, 0, 1], 3), vec![2, 3, 1]);
        // The player into slot 1, the winner to the player's old slot 2.
        assert_eq!(roles(&[2, 0, 1], 3, &own), vec![1, 3, 2]);
        // A row of slot 2: the player there already.
        let other = EndingRow { flags: 0x40, ..own };
        assert_eq!(roles(&[2, 0, 1], 3, &other), vec![2, 3, 1]);
        // The player's win: the list player first.
        assert_eq!(roles(&[0, 2, 1], 3, &own), vec![1, 3, 2]);
    }

    /// The kind's eight rows out of `InGameCommon.bun`: the four scenes,
    /// two cameras each, every row enabled and slot 1 the player's on a
    /// `0x80` row, 2 on the others.
    #[test]
    fn the_rows_are_the_four_scenes() {
        let Some(tables) = tables() else {
            return;
        };
        let rows: Vec<(String, u8, u8)> = tables
            .ending
            .iter()
            .map(|row| {
                let name = SCENES
                    .iter()
                    .find(|name| bstring_hash(name) == row.hash)
                    .map_or(format!("{:08X}", row.hash), |n| n.to_string());
                (name, row.camera, row.flags)
            })
            .collect();
        let want: Vec<(String, u8, u8)> = [
            ("EndingNis01", 2, 0xC0),
            ("EndingNis01", 3, 0x40),
            ("EndingNis02", 0, 0x40),
            ("EndingNis02", 1, 0xC0),
            ("EndingNis03", 0, 0x40),
            ("EndingNis03", 1, 0xC0),
            ("EndingNis04", 0, 0x40),
            ("EndingNis04", 1, 0xC0),
        ]
        .iter()
        .map(|(n, c, f)| (n.to_string(), *c, *f))
        .collect();
        assert_eq!(rows, want);
        assert_eq!(bstring_hash("EndingNis01"), 0xEEB8_BC5F);
        for row in &tables.ending {
            assert_eq!((row.slot_flagged, row.slot_other), (1, 2), "{row:?}");
        }
    }

    /// `0x42FF50` offline, as the original's code reads.
    #[test]
    fn the_players_gate() {
        let one = Players::PORT;
        // The first player's rows only.
        assert!(players_permit(0xC0, &one, 4001));
        assert!(!players_permit(0x40, &one, 4001));
        assert!(!players_permit(0x80, &one, 4001));
        // The downhill drifts refused to one local player, not two.
        for track in 0x104E..=0x1053 {
            assert!(!players_permit(0xC0, &one, track), "{track}");
            let two = Players { local: 2, ..one };
            assert!(players_permit(0xC0, &two, track), "{track}");
        }
        assert!(players_permit(0xC0, &one, 0x104D));
        assert!(players_permit(0xC0, &one, 0x1054));
        // No human of index 0 or 1: the other rows.
        let none = Players {
            first: false,
            ..one
        };
        assert!(players_permit(0x40, &none, 4001));
        assert!(!players_permit(0xC0, &none, 4001));
        let second = Players {
            first: false,
            second: true,
            ..one
        };
        assert!(players_permit(0xC0, &second, 4001));
        assert!(!players_permit(0x40, &second, 4001));
        // Online by `+0x1D`.
        let online = Players {
            online: true,
            online_first: true,
            ..one
        };
        assert!(players_permit(0xC0, &online, 4174));
        assert!(!players_permit(0x40, &online, 4001));
        let other = Players {
            online_first: false,
            ..online
        };
        assert!(players_permit(0x40, &other, 4001));
        assert!(!players_permit(0xC0, &other, 4001));
    }

    #[test]
    fn the_drive_and_memory_gates() {
        let donuts = bstring_hash(DONUTS);
        let small = bstring_hash(SMALL);
        let other = bstring_hash("EndingNis02");
        assert!(drive_permits(donuts, 1.0));
        assert!(!drive_permits(donuts, 0.8));
        assert!(!drive_permits(donuts, 0.5));
        assert!(drive_permits(other, 0.0));
        assert!(memory_permits(other, FREE_FLOOR));
        assert!(!memory_permits(other, FREE_FLOOR - 1));
        assert!(memory_permits(small, 0));
        assert!(memory_permits(donuts, PORT_FREE));
    }

    #[test]
    fn which_races_end_in_a_scene() {
        for race_type in [0, 1, 2, 3, 4, 5, 6, 9] {
            assert!(wanted(race_type, false, false), "{race_type}");
            assert!(!wanted(race_type, true, false), "{race_type}");
        }
        // A drag race, career or Quick Race: its scene.
        assert!(wanted(RACE, false, true));
        // The dyno's test run: its scene (`DynoExit`, `dyno_flow`).
        assert!(wanted(DYNO, true, false));
        // A drag test run: its results stay up.
        assert!(!wanted(RACE, true, true));
        assert!(!wanted(DYNO, true, true));
        assert!(!wanted(OUTRUN, false, false));
    }

    /// One offline player: rows 0, 3, 5 and 7, the donuts' only for a rear
    /// driven car; the player in slot 1, the racers after it.
    #[test]
    fn a_race_picks_among_the_first_players_rows() {
        let Some(tables) = tables() else {
            return;
        };
        let request = Request {
            track: 4002,
            backward: false,
            rear_share: 1.0,
            free: PORT_FREE,
            players: Players::PORT,
            seed: 1,
        };
        let ask = |track: i32, backward: bool, change: &dyn Fn(&mut Request)| {
            let mut r = Request {
                track,
                backward,
                ..request
            };
            change(&mut r);
            select(&tables, &r).map(|pick| pick.candidates)
        };
        let mut seen = std::collections::BTreeSet::new();
        for seed in 0..64 {
            let pick = select(&tables, &Request { seed, ..request }).unwrap();
            assert_eq!(pick.candidates, vec![0, 3, 5, 7]);
            seen.insert(pick.row.index);
            assert_eq!(player_slot(&pick.row), 1);
            assert_eq!(roles(&[0, 1, 2, 3], 4, &pick.row), vec![1, 2, 3, 4]);
        }
        assert_eq!(seen.len(), 4, "{seen:?}");
        // A car not rear-driven: no donuts.
        assert_eq!(
            ask(4002, false, &|r| r.rear_share = 0.0),
            Some(vec![3, 5, 7])
        );
        // Too little free: EndingNis04's row alone.
        assert_eq!(ask(4002, false, &|r| r.free = 0), Some(vec![7]));
        // A downhill drift: none.
        assert_eq!(ask(4175, false, &|_| ()), None);
        // Track 4001 run forward lets none by (`0xFF00`); backward, all but
        // EndingNis04's (`0xFF3F`).
        assert_eq!(ask(4001, false, &|_| ()), None);
        assert_eq!(ask(4001, true, &|_| ()), Some(vec![0, 3, 5]));
        // 4083 forward, EndingNis02's two rows (`0x000C`): the first
        // player's, row 3.
        assert_eq!(ask(4083, false, &|_| ()), Some(vec![3]));
    }

    /// The filters' ending words, a few by track; a track with no row lets
    /// all eight by.
    #[test]
    fn the_filters_ending_words() {
        let Some(tables) = tables() else {
            return;
        };
        let unknown = tables
            .forward
            .iter()
            .map(|f| i32::from(f.track))
            .max()
            .unwrap()
            + 1;
        for row in 0..8 {
            assert!(track_permits(&tables.forward, row, unknown));
        }
        let mask = |filters: &[Filter], track: u16| {
            filters
                .iter()
                .find(|f| f.track == track)
                .map(|f| f.ending_mask)
        };
        assert_eq!(mask(&tables.forward, 4001), Some(0xFF00));
        assert_eq!(mask(&tables.forward, 4002), Some(0xFFFF));
        assert_eq!(mask(&tables.forward, 4083), Some(0x000C));
        assert_eq!(mask(&tables.backward, 4001), Some(0xFF3F));
        assert_eq!(mask(&tables.backward, 4083), Some(0xFFEC));
        assert_eq!((tables.forward.len(), tables.backward.len()), (54, 28));
    }

    /// The other cars after the player in their order; the player swapped
    /// into slot 2 on a row without `0x80`; nine cars leave the ninth out.
    #[test]
    fn the_slots() {
        let row = EndingRow {
            index: 2,
            hash: bstring_hash("EndingNis02"),
            camera: 0,
            flags: 0x40,
            slot_flagged: 1,
            slot_other: 2,
        };
        assert_eq!(roles(&[0, 1, 2], 3, &row), vec![2, 1, 3]);
        let own = EndingRow { flags: 0xC0, ..row };
        assert_eq!(roles(&[0], 1, &own), vec![1]);
        let nine: Vec<usize> = (0..9).collect();
        assert_eq!(roles(&nine, 9, &own), vec![1, 2, 3, 4, 5, 6, 7, 8, 0]);
    }

    /// The four scenes' headers: context 1, 550 frames, no countdown; the
    /// lines a sprint and a circuit anchor at.
    #[test]
    fn the_scenes_are_context_one() {
        let Some(tables) = tables() else {
            return;
        };
        let Some(root) = game_file(nis_intro::COMMON_FILE).and_then(|path| {
            path.rsplit_once("/GLOBAL")
                .map(|(root, _)| root.to_string())
        }) else {
            return;
        };
        for (index, name) in SCENES.iter().enumerate() {
            let hash = bstring_hash(name);
            let file = tables
                .files(hash)
                .unwrap()
                .iter()
                .find(|f| f.contains("BundleB"))
                .unwrap()
                .replace('\\', "/");
            let bundle = crate::nis_bundle::SceneBundle::read(&format!("{root}/{file}")).unwrap();
            let header = bundle.header;
            assert_eq!(header.hash, hash, "{name}");
            assert_eq!(header.context, 1, "{name}");
            assert_eq!((header.end_frame, header.start_frame), (550, 550), "{name}");
            assert_eq!(name, &self::name(index as u32 + 1).unwrap());
            // Context 1's anchor: a half turn from the marker.
            assert_eq!(
                crate::nis_cars::scene_flags(header.context, false),
                (false, false, false)
            );
        }
        assert_eq!(crate::nis_cars::scene_flags(0, false), (true, false, false));
        assert_eq!(crate::nis_cars::scene_flags(2, false), (true, false, false));
        assert_eq!(crate::nis_cars::scene_flags(3, false), (false, true, true));
        assert_eq!(crate::nis_cars::scene_flags(4, true), (true, false, false));
        assert_eq!(crate::nis_cars::scene_flags(4, false), (false, true, false));
        let markers = std::fs::read(format!("{root}/TRACKS/ROUTESL4RA/TrackPosMarkersAll.bin"))
            .map(|bytes| crate::test_track::parse_markers(&bytes))
            .unwrap();
        // A circuit's anchor is its start line, a sprint's its finish.
        let start = nis_intro::start_line(&markers, 4001, false).unwrap();
        assert_eq!(line(&markers, 4001, false, false), Some(start));
        let sprint = markers
            .iter()
            .find(|m| m.kind == Kind::ForwardFinishLine)
            .unwrap();
        assert!(line(&markers, sprint.track, false, true).is_some());
        assert_ne!(
            line(&markers, sprint.track, false, true),
            line(&markers, sprint.track, false, false)
        );
    }

    fn root() -> Option<String> {
        let path = game_file(nis_intro::COMMON_FILE)?;
        Some(path.rsplit_once("/GLOBAL")?.0.to_string())
    }

    /// Frames of no game time until the load answers; each frame's engine.
    fn wait(
        director: &mut Director,
        ground: &dyn Fn([f32; 3]) -> Option<f32>,
    ) -> Vec<Option<(f32, f32)>> {
        let mut engines = Vec::new();
        for _ in 0..20_000 {
            if director.playing() || !director.active() {
                return engines;
            }
            engines.push(director.update(0.0, ground).engine);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        panic!("the load never answered");
    }

    /// The race-end scene's LOADING state as the executable holds it: kind
    /// 5 (`cmp [esi+8], 5` at `0x6039B6`) streams at the line (`0x430430`);
    /// `PC_Loading.fng` pushed at its enter (`0x6039A9`) and popped at its
    /// leave (`0x603A13` calling `0x4A9310`); its update starts the scene
    /// (`0x43BAA0`) until `0x827EA4` clears, then `0x603630(7)`. The
    /// post-race pages popped at state 7's leave (`0x4A46B0`) and pushed at
    /// its enter (`0x4A46E0`), both on the queue `0x8363DC`.
    #[test]
    fn the_loading_screen_is_the_loading_states() {
        assert!(loading_screen_up(true, true));
        assert!(!loading_screen_up(false, true));
        assert!(!loading_screen_up(true, false));
    }

    /// A played ending keeps the player's engine on the scene's control from
    /// its load (idle) through its start frame and on, until it is stopped;
    /// no fallback.
    #[test]
    fn an_ending_holds_the_engines_to_its_stop() {
        let Some(root) = root() else {
            return;
        };
        let request = Request {
            track: 4002,
            backward: false,
            rear_share: 1.0,
            free: PORT_FREE,
            players: Players::PORT,
            seed: 7,
        };
        let ground = |_: [f32; 3]| Some(10.0);
        let mut director = begin(root, request, vec![2, 0, 1, 3], ([0.0; 3], 0), || {});
        director.set_voiced([true; 8]);
        // The LOADING state's screen up from the begin to the start.
        assert!(loading_screen_up(director.loading(), true));
        let loading = wait(&mut director, &ground);
        assert!(director.playing(), "{:?}", director.take_log());
        assert!(!loading_screen_up(director.loading(), true));
        assert!(loading
            .iter()
            .all(|engine| *engine == Some(nis_intro::LOADING_IDLE)));
        let mut racers = 0;
        for _ in 0..(25 * 30) {
            let update = director.update(1.0 / 30.0, &ground);
            assert!(update.holding);
            assert!(update.engine.is_some());
            assert!(update.actions.engine_of(0).is_some());
            racers += (1..4)
                .filter(|&car| update.actions.engine_of(car).is_some())
                .count();
        }
        let log = director.take_log().join(" | ");
        assert!(log.contains("released at"), "{log}");
        assert!(racers > 0, "{log}");
        assert!(director.active() && director.holding());
        director.end();
        assert!(!director.active() && !director.take_fallback());
    }

    /// No row let by: the load ends with no scene and the fallback is due
    /// once; stopped first, none.
    #[test]
    fn no_ending_is_the_fallback() {
        let Some(root) = root() else {
            return;
        };
        let request = Request {
            track: 4001,
            backward: false,
            rear_share: 1.0,
            free: PORT_FREE,
            players: Players::PORT,
            seed: 7,
        };
        let ground = |_: [f32; 3]| Some(10.0);
        let mut director = begin(root.clone(), request, vec![1, 0], ([0.0; 3], 0), || {});
        assert!(director.loading());
        wait(&mut director, &ground);
        // No scene: the loading screen down, the pages up, the fallback.
        assert!(!director.loading() && !director.active());
        assert!(director.take_fallback());
        assert!(!director.take_fallback());
        assert!(director.take_log().join(" ").contains("no ending"));
        let mut stopped = begin(root, request, vec![0, 1], ([0.0; 3], 0), || {});
        stopped.end();
        wait(&mut stopped, &ground);
        assert!(!stopped.take_fallback());
    }

    /// A plan reads its files: the scene's bundle, its event track beside
    /// it (none for EndingNis04, which plays without one).
    #[test]
    fn a_plan_loads() {
        let Some(path) = game_file(nis_intro::COMMON_FILE) else {
            return;
        };
        let root = path.rsplit_once("/GLOBAL").unwrap().0.to_string();
        let request = Request {
            track: 4002,
            backward: false,
            rear_share: 1.0,
            free: PORT_FREE,
            players: Players::PORT,
            seed: 7,
        };
        let prepared = prepare(&root, &request, &[0, 1, 2, 3]).unwrap();
        assert!(
            prepared.plan.bundle.contains("EndingNis"),
            "{:?}",
            prepared.plan
        );
        assert_eq!(prepared.plan.roles, Some(vec![1, 2, 3, 4]));
        assert!((1..=4).contains(&prepared.plan.scene));
        assert!(prepared.loaded.camera.is_some(), "{:?}", prepared.plan);
    }
}
