//! Which intro a race asks for (item 157, research note O7:
//! `o7_scene_selection_spec.json`, `o7_normal_selection_spec.json`,
//! `o7_lifecycle_spec.json`'s request).
//!
//! The tables are in `GLOBAL/InGameCommon.bun`, in the container
//! `0x80037050`: **`0x37070`**, the selector (`0x431870`), and **`0x37060`**,
//! the scene index (`0x435BE0`).
//!
//! **A race** (`0x437160` finds the request kind: 4 for the free-roam
//! auxiliary, 3 in a network session, else 0, every offline race).
//! `0x5F00F0` on `0x89CF48` is the network test: the session's byte
//! `+0x21`, set as an online race starts (`0x601C80`, from the online
//! lobby's `0x4E4A30` and the session manager), or the LAN and online
//! counts `0x8669F4` and `0x866A14` over 0. The loader asks only for a
//! race (`0x57FA7E`): not in free roam or a race of mode 1 and no laps
//! (`0x5ED990`), not on the boot-into-a-race path (`0x864FAC`, set by
//! `0x4FEF60` and `0x580130`). **Kind 3** (`0x436840`) has six rows, the
//! intros `IntroNis08, 12, 13, 20, 14, 21`. A row is eligible when it is enabled (flag `0x40`),
//! every human's role bit is among its flags, the car count is between its
//! bounds, the track class is its class (or a class-3 track of two cars or
//! fewer for `IntroNis13`) and the track's direction filter lets it by
//! (`0x430160`: 54 forward rows and 28 backward, each a track and a 16-bit
//! mask of the rows allowed). One eligible row is picked by the seed's
//! remainder from a local copy of the generator (`0x43C140`), and the
//! camera is the row's own for the first local human's role.
//!
//! **Kind 0** (`0x436840` case 0, the normal selector, an offline race's)
//! plays nothing while `0x865014` is set and the override `0x865028` if
//! one is (debug globals no menu sets); the dyno's track `0x1262` gets
//! `DynoEnter`; otherwise only with Crowd On (`0x5BF6D0`, `g_CrowdEnable`
//! `0x870CD0`) does it pick: of the 42 rows, those the track's direction
//! filter lets by (`0x430070`, the same 54 forward and 28 backward rows,
//! their 32-bit mask at `+4` for rows 0 to 31 and 16-bit at `+8` past
//! them) and the gates admit (`0x42FE00`: enabled, the humans' role bits
//! among its flags, the count in bounds, the class (`0x42FCF0`), the
//! hydraulics of `IntroNis15` (`0x42FD60`), an SUV event's `IntroNis08`
//! and `12`; two local players `0x42FDA0`), one at random off the global
//! seed `0x7EA624` (`0x43C1C0`), with the row's own camera (byte 4).
//! Crowd Off or no row is no scene, and the countdown is the race's own.
//!
//! The index maps a scene's hash to its bundle files.

use std::io::{Read, Seek, SeekFrom};

use crate::native_math::bounded;
use crate::world_anim::bstring_hash;

/// The selector chunk and the index chunk.
pub const CHUNK_SELECTOR: u32 = 0x0003_7070;
pub const CHUNK_INDEX: u32 = 0x0003_7060;
const CONTAINER: u32 = 0x8003_7050;

/// `0x7EA624`'s starting value, in the executable's file.
pub const NORMAL_SEED: u32 = 12_345_678;

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

/// One selector row (the kind 0 and kind 3 tables share their head).
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub index: usize,
    /// The row's place in the selector chunk (for the camera bytes).
    pub relative: usize,
    pub hash: u32,
    pub camera: u8,
    pub flags: u8,
    pub min_cars: u8,
    pub max_cars: u8,
    pub track_class: u8,
    /// Kind 3: the camera for each role, from byte 12.
    pub role_cameras: [u8; 8],
}

/// A direction filter row (`0x430160`): a track and what it lets by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Filter {
    pub track: u16,
    /// Kind 3: the 16-bit mask of rows.
    pub intro_mask: u16,
    /// Kind 0: the 48 rows' mask, the low 32 bits then the next 16.
    pub normal_low: u32,
    pub normal_high: u16,
    /// Kind 1, the endings: the 16-bit mask of rows at `+10` (`0x4300F0`
    /// reads `puVar4[i * 6 + 5]`).
    pub ending_mask: u16,
}

/// One ending row (kind 1, `0x436840` case 1): eight bytes from `0x25C`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EndingRow {
    pub index: usize,
    pub hash: u32,
    /// Byte 4: the scene's camera (`0x436840` keeps it as the pick's).
    pub camera: u8,
    /// Byte 5: `0x40` enabled, `0x80` the first player's own row
    /// (`0x42FF50`).
    pub flags: u8,
    /// Bytes 6 and 7: the scene slot (one-based) the first local player's
    /// car is put in, on a `0x80` row and on any other (`0x4328B0`'s
    /// context 1 branch, `0x4307F0`).
    pub slot_flagged: u8,
    pub slot_other: u8,
}

/// A scene in the index.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndexScene {
    pub hash: u32,
    /// Its bundle files, the common group then the scene's (`NIS\...`).
    pub files: Vec<String>,
}

/// The selector's and the index's tables.
#[derive(Clone, Debug)]
pub struct Tables {
    selector: Vec<u8>,
    pub normal: Vec<Row>,
    pub race: Vec<Row>,
    /// Kind 1: the endings' eight rows.
    pub ending: Vec<EndingRow>,
    pub forward: Vec<Filter>,
    pub backward: Vec<Filter>,
    pub scenes: Vec<IndexScene>,
}

impl Tables {
    /// Reads the chunks out of `InGameCommon.bun` with seeks.
    pub fn read(path: &str) -> Result<Tables, String> {
        let mut file = std::fs::File::open(path).map_err(|e| format!("{path}: {e}"))?;
        let length = file
            .seek(SeekFrom::End(0))
            .map_err(|e| format!("{path}: {e}"))?;
        let mut at = 0u64;
        while at + 8 <= length {
            let mut head = [0u8; 8];
            file.seek(SeekFrom::Start(at))
                .and_then(|_| file.read_exact(&mut head))
                .map_err(|e| format!("{path} at {at}: {e}"))?;
            let id = u32::from_le_bytes([head[0], head[1], head[2], head[3]]);
            let size = u64::from(u32::from_le_bytes([head[4], head[5], head[6], head[7]]));
            if at + 8 + size > length {
                break;
            }
            if id == CONTAINER {
                let mut body = vec![0u8; size as usize];
                file.read_exact(&mut body)
                    .map_err(|e| format!("{path} at {at}: {e}"))?;
                return Tables::parse_container(&body);
            }
            at += 8 + size;
        }
        Err(format!("{path}: no selector container"))
    }

    /// The tables out of the container's body (`0x37060` and `0x37070`).
    pub fn parse_container(body: &[u8]) -> Result<Tables, String> {
        let mut selector = None;
        let mut index = None;
        let mut at = 0usize;
        while at + 8 <= body.len() {
            let (Some(id), Some(size)) = (u32_at(body, at), u32_at(body, at + 4)) else {
                break;
            };
            let size = size as usize;
            let Some(payload) = body.get(at + 8..at + 8 + size) else {
                break;
            };
            match id {
                CHUNK_SELECTOR => selector = Some(payload.to_vec()),
                CHUNK_INDEX => index = Some(payload.to_vec()),
                _ => {}
            }
            at += 8 + size;
        }
        Tables::parse(
            selector.ok_or("no selector chunk")?,
            &index.ok_or("no index chunk")?,
        )
    }

    pub fn parse(selector: Vec<u8>, index: &[u8]) -> Result<Tables, String> {
        let count = |k: usize| u32_at(&selector, 4 * k).ok_or("a short selector");
        let (normal_count, race_count, forward_count, backward_count) = (
            count(0)? as usize,
            count(3)? as usize,
            count(5)? as usize,
            count(6)? as usize,
        );
        let row = |index: usize, base: usize, stride: usize| -> Result<Row, String> {
            let relative = base + index * stride;
            let raw = selector
                .get(relative..relative + stride)
                .ok_or("a short selector row")?;
            let mut role_cameras = [0u8; 8];
            if stride >= 20 {
                role_cameras.copy_from_slice(&raw[12..20]);
            }
            Ok(Row {
                index,
                relative,
                hash: u32_at(raw, 0).ok_or("a short row")?,
                camera: raw[4],
                flags: raw[5],
                min_cars: raw[6],
                max_cars: raw[7],
                track_class: raw[8],
                role_cameras,
            })
        };
        let normal = (0..normal_count)
            .map(|i| row(i, 0x1C, 12))
            .collect::<Result<Vec<_>, _>>()?;
        let race = (0..race_count)
            .map(|i| row(i, 0x2BC, 20))
            .collect::<Result<Vec<_>, _>>()?;
        let filters = |base: usize, count: usize| -> Result<Vec<Filter>, String> {
            (0..count)
                .map(|i| {
                    let at = base + 12 * i;
                    Ok(Filter {
                        track: u16_at(&selector, at).ok_or("a short filter")?,
                        intro_mask: u16_at(&selector, at + 2).ok_or("a short filter")?,
                        normal_low: u32_at(&selector, at + 4).ok_or("a short filter")?,
                        normal_high: u16_at(&selector, at + 8).ok_or("a short filter")?,
                        ending_mask: u16_at(&selector, at + 10).ok_or("a short filter")?,
                    })
                })
                .collect()
        };
        // Kind 1 (`0x436840` case 1): eight bytes a row from `0x25C`
        // (`0x827AD4 + 0x97 * 4`), its count the header's second word.
        let ending_count = count(1)? as usize;
        let ending = (0..ending_count)
            .map(|index| {
                let at = 0x25C + 8 * index;
                let raw = selector.get(at..at + 8).ok_or("a short ending row")?;
                Ok(EndingRow {
                    index,
                    hash: u32_at(raw, 0).ok_or("a short ending row")?,
                    camera: raw[4],
                    flags: raw[5],
                    slot_flagged: raw[6],
                    slot_other: raw[7],
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        let forward = filters(0x37C, forward_count)?;
        let backward = filters(0x91C, backward_count)?;
        // The index: a count, then (hash, packed) pairs; the packed word's
        // bytes are the common group's count and start and the scene's;
        // 64-byte path records from 0x808.
        let scenes_count = u32_at(index, 0).ok_or("a short index")? as usize;
        let path = |i: usize| -> Option<String> {
            let raw = index.get(0x808 + 64 * i..0x808 + 64 * i + 64)?;
            let stop = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
            Some(String::from_utf8_lossy(&raw[..stop]).into_owned())
        };
        let scenes = (0..scenes_count)
            .map(|i| {
                let hash = u32_at(index, 4 + 8 * i).ok_or("a short index")?;
                let packed = u32_at(index, 8 + 8 * i)
                    .ok_or("a short index")?
                    .to_le_bytes();
                let mut files = Vec::new();
                for (start, count) in [(packed[1], packed[0]), (packed[3], packed[2])] {
                    for j in start..start.saturating_add(count) {
                        files.push(path(usize::from(j)).ok_or("a short index")?);
                    }
                }
                Ok(IndexScene { hash, files })
            })
            .collect::<Result<Vec<_>, String>>()?;
        Ok(Tables {
            selector,
            normal,
            race,
            ending,
            forward,
            backward,
            scenes,
        })
    }

    /// A scene's number, from its bundle file name (`IntroNis08` is 8).
    pub fn scene_number(&self, hash: u32) -> Option<u32> {
        let scene = self.scenes.iter().find(|s| s.hash == hash)?;
        scene.files.iter().find_map(|file| {
            let at = file.find("IntroNis")? + "IntroNis".len();
            file.get(at..at + 2)?.parse().ok()
        })
    }

    /// `0x435BE0`: the files of the scene with `hash`, the first match in
    /// the index.
    pub fn files(&self, hash: u32) -> Option<&[String]> {
        self.scenes
            .iter()
            .find(|s| s.hash == hash)
            .map(|s| s.files.as_slice())
    }

    fn selector_byte(&self, at: usize) -> Option<u8> {
        self.selector.get(at).copied()
    }
}

/// One of the race's cars as the selectors see it (`descriptor + 0x14`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RaceCar {
    /// 1 a human's, 2 the computer's.
    pub kind: u8,
    /// The descriptor's role byte (signed).
    pub role: i8,
    /// A remote (online) player.
    pub remote: bool,
}

/// `0x431F10`: the eight words of the race's context (count, humans,
/// their role bits, the others' index bits, track, class).
pub fn context(cars: &[RaceCar], track: i32, track_class: i32) -> [u32; 8] {
    let (mut humans, mut human, mut ai) = (0u32, 0u32, 0u32);
    for (i, car) in cars.iter().enumerate() {
        if car.kind == 1 {
            humans += 1;
            human |= 1u32 << (((i32::from(car.role as u8) - 1) & 31) as u32);
        } else {
            ai |= 1u32 << (i & 31);
        }
    }
    [
        cars.len() as u32,
        humans,
        human,
        ai,
        track as u32,
        track_class as u32,
        0,
        0,
    ]
}

/// `0x430160`/`0x430070`: whether the track's direction filter lets row
/// `candidate` by; a track with no filter row lets every one.
fn passes(filters: &[Filter], candidate: u32, track: i32, normal: bool) -> bool {
    let Some(row) = filters.iter().find(|f| i32::from(f.track) == track) else {
        return true;
    };
    if normal {
        if candidate < 32 {
            row.normal_low & (1 << (candidate & 31)) != 0
        } else {
            u32::from(row.normal_high) & (1 << ((candidate - 32) & 31)) != 0
        }
    } else {
        u32::from(row.intro_mask) & (1 << (candidate & 31)) != 0
    }
}

/// `IntroNis13`'s hash: the exception of `0x42FFD0`.
fn intro13() -> u32 {
    bstring_hash("IntroNis13")
}

/// `0x430020`/`0x42FFD0`: whether a kind 3 row fits the context.
pub fn permitted(row: &Row, ctx: &[u32; 8]) -> bool {
    let flags = u32::from(row.flags);
    let number = ctx[0];
    let class = ctx[5] as i32;
    let class_ok = class == i32::from(row.track_class)
        || (class == 3 && row.track_class == 2 && number <= 2 && row.hash == intro13());
    flags & 64 != 0
        && flags & ctx[2] == ctx[2]
        && u32::from(row.min_cars) as i64 <= i64::from(number as i32)
        && i64::from(number as i32) <= i64::from(row.max_cars)
        && class_ok
}

/// The race's camera choice for the first local human (`0x436D29`): that
/// role's camera of the row, or the row's own camera without one. Reads the
/// selector chunk unguarded, as the original does.
fn race_camera(tables: &Tables, row: &Row, cars: &[RaceCar]) -> (u8, Option<usize>) {
    for (index, car) in cars.iter().enumerate() {
        if car.kind == 1 && !car.remote {
            let at = row.relative as i64 + 11 + i64::from(car.role);
            let camera = usize::try_from(at)
                .ok()
                .and_then(|at| tables.selector_byte(at))
                .unwrap_or(row.camera);
            return (camera, Some(index));
        }
    }
    (row.camera, None)
}

/// The race's inputs to a selection.
#[derive(Clone, Debug)]
pub struct Request<'a> {
    pub cars: &'a [RaceCar],
    pub track: i32,
    /// The track record's class byte (`+0xF6`).
    pub track_class: i32,
    /// 1 forward; any other value is backward.
    pub param3: u32,
    /// The generator's state: kind 3's global seed (`0x89D00C`) or kind 0's
    /// (`0x7EA624`).
    pub seed: u32,
    /// `0x870CD0` is not zero: the intros play at all.
    pub enabled: bool,
}

/// What a selection came to (`0x436840`'s four outputs).
#[derive(Clone, Debug, PartialEq)]
pub struct Pick {
    pub hash: u32,
    pub camera: u8,
    /// 4 the race's table (kind 3), 1 the normal one, 0 an override.
    pub kind: u8,
    pub row: usize,
    /// The rows that were eligible, in table order.
    pub candidates: Vec<usize>,
    /// The seed after the pick: kind 3's is a local copy and the global one
    /// stays; kind 0's moves on.
    pub seed: u32,
    /// The local human the camera was chosen for, if any.
    pub camera_for: Option<usize>,
}

/// `0x436840`, kind 3: the race's six-row table. `None` where the original
/// returns false (an early gate, no eligible row, or the intros off).
pub fn select_race(tables: &Tables, request: &Request) -> Option<Pick> {
    let ctx = context(request.cars, request.track, request.track_class);
    let filters = if request.param3 == 1 {
        &tables.forward
    } else {
        &tables.backward
    };
    let candidates: Vec<usize> = tables
        .race
        .iter()
        .filter(|row| {
            passes(filters, row.index as u32, request.track, false) && permitted(row, &ctx)
        })
        .map(|row| row.index)
        .collect();
    if candidates.is_empty() || !request.enabled {
        return None;
    }
    // The pick is the old seed's remainder, the next state kept local.
    let (_, pick) = bounded(request.seed, candidates.len() as u32);
    let row = &tables.race[candidates[pick as usize]];
    let (camera, camera_for) = race_camera(tables, row, request.cars);
    Some(Pick {
        hash: row.hash,
        camera,
        kind: 4,
        row: row.index,
        candidates,
        seed: request.seed,
        camera_for,
    })
}

/// The gates the normal selector adds to a row (`0x42FE00` and after).
#[derive(Clone, Copy, Debug)]
pub struct NormalGates {
    /// The number of local players (`0x8900BC`).
    pub players: u32,
    /// The event's SUV byte, where the event has one.
    pub event_suv: Option<i32>,
    /// The first player's car descriptor's role byte.
    pub player_role: u8,
    /// The tuning byte `+0x581` of that car (signed).
    pub tuning: u8,
}

impl Default for NormalGates {
    fn default() -> Self {
        NormalGates {
            players: 1,
            event_suv: None,
            player_role: 1,
            tuning: 0,
        }
    }
}

/// `0x42FE00`, `0x42FCF0`, `0x42FD60` and `0x42FDA0`: a kind 0 row.
pub fn permitted_normal(tables: &Tables, row: &Row, ctx: &[u32; 8], gates: &NormalGates) -> bool {
    let flags = u32::from(row.flags);
    let class = ctx[5] as i32;
    let row_class = i32::from(row.track_class);
    let scene = tables.scene_number(row.hash);
    let count = i64::from(ctx[0] as i32);
    if !(flags & 64 != 0
        && flags & ctx[2] == ctx[2]
        && i64::from(row.min_cars) <= count
        && count <= i64::from(row.max_cars))
    {
        return false;
    }
    let class_ok = class == row_class
        || (class == 3 && row_class == 2 && count <= 2 && scene == Some(13) && row.camera == 0)
        || (class == 1 && row_class == 2 && gates.players == 2);
    if !class_ok {
        return false;
    }
    let tuning = gates.tuning as i8;
    if scene == Some(15) && gates.player_role == 2 && tuning <= 1 {
        return false;
    }
    if gates.event_suv == Some(1) && !matches!(scene, Some(8) | Some(12)) {
        return false;
    }
    if gates.players == 2
        && !matches!(
            (scene, row.camera),
            (Some(12), 2) | (Some(13), 0) | (Some(13), 2)
        )
    {
        return false;
    }
    true
}

/// How a kind 0 selection came out.
#[derive(Clone, Debug, PartialEq)]
pub enum NormalBranch {
    Disabled,
    Override,
    Dyno,
    PlaybackDisabled,
    Empty,
    Table,
}

/// The kind 0 result with the branch it took (the fixtures name it).
#[derive(Clone, Debug, PartialEq)]
pub struct NormalPick {
    pub pick: Option<Pick>,
    pub branch: NormalBranch,
}

/// The track number of the dyno (`0x1262`): its scene is `DynoEnter`.
pub const DYNO_TRACK: i32 = 0x1262;

/// `0x437160`'s normal selector (request kind 0).
#[allow(clippy::too_many_arguments)]
pub fn select_normal(
    tables: &Tables,
    request: &Request,
    disabled: bool,
    override_hash: u32,
    override_camera: u8,
    gates: &NormalGates,
) -> NormalPick {
    if disabled {
        return NormalPick {
            pick: None,
            branch: NormalBranch::Disabled,
        };
    }
    let simple = |hash: u32, camera: u8, branch: NormalBranch| NormalPick {
        pick: Some(Pick {
            hash,
            camera,
            kind: 0,
            row: 0,
            candidates: Vec::new(),
            seed: request.seed,
            camera_for: None,
        }),
        branch,
    };
    if override_hash != 0 {
        return simple(override_hash, override_camera, NormalBranch::Override);
    }
    if request.track == DYNO_TRACK {
        return simple(bstring_hash("DynoEnter"), 0, NormalBranch::Dyno);
    }
    if !request.enabled {
        return NormalPick {
            pick: None,
            branch: NormalBranch::PlaybackDisabled,
        };
    }
    let ctx = context(request.cars, request.track, request.track_class);
    let filters = if request.param3 == 1 {
        &tables.forward
    } else {
        &tables.backward
    };
    let candidates: Vec<usize> = tables
        .normal
        .iter()
        .filter(|row| {
            passes(filters, row.index as u32, request.track, true)
                && permitted_normal(tables, row, &ctx, gates)
        })
        .map(|row| row.index)
        .collect();
    if candidates.is_empty() {
        return NormalPick {
            pick: None,
            branch: NormalBranch::Empty,
        };
    }
    let (next, pick) = bounded(request.seed, candidates.len() as u32);
    let row = &tables.normal[candidates[pick as usize]];
    NormalPick {
        pick: Some(Pick {
            hash: row.hash,
            camera: row.camera,
            kind: 1,
            row: row.index,
            candidates,
            seed: next,
            camera_for: None,
        }),
        branch: NormalBranch::Table,
    }
}

/// `0x437160`: the request kind a race makes, and the direction it passes.
/// `auxiliary` is `0x827EE0 != 0`; `controller` is `0x5F00F0` on
/// `0x89CF48`, a network session (its byte `+0x21`, or the LAN and online
/// counts `0x8669F4` and `0x866A14` over 0): never in the port.
pub fn request_kind(auxiliary: bool, controller: bool) -> u8 {
    if auxiliary {
        4
    } else if controller {
        3
    } else {
        0
    }
}

/// `0x89E7A4`'s direction to the filters' `param3`: 0 forward is 1, 1
/// backward is 2, anything else 0.
pub fn param3(direction: i32) -> u32 {
    match direction {
        0 => 1,
        1 => 2,
        _ => 0,
    }
}

/// The race timing of a selection whose playback is off (`0x436F08`): the
/// start seconds and the race's `+0xC` for the scene's start and countdown
/// frames. The defaults are 180 and 260 for a scene with no row of its own.
pub fn race_timing(start_frame: i32, countdown_frame: i32) -> (f32, f32) {
    let ratio = 1.0f64 / 30.0;
    let start = f64::from((f64::from(start_frame) * ratio) as f32);
    let end = f64::from(countdown_frame) * ratio;
    (
        start as f32,
        ((end - start) * f64::from(f32::from_bits(0x3EAA_AAAB))) as f32,
    )
}

/// The countdown frames the research read for the six race rows
/// (`0x436F08`): `(scene, start, countdown)`.
pub const ROW_TIMINGS: [(u32, i32, i32); 6] = [
    (8, 180, 260),
    (12, 200, 322),
    (13, 180, 265),
    (14, 200, 320),
    (20, 200, 311),
    (21, 180, 275),
];
