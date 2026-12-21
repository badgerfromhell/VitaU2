//! CareerNis1, a new career's first scene in the world (item 70).
//!
//! The front end's way into the world (`0x5404A0`) asks it on the session's
//! first entry (`0x86347C` clear) with the first night's tutorial at state 0
//! (`0x861E7C`, the career's `+0x713C`): the scene manager's (`0x827E88`)
//! `+0x60` (`0x4305D0`). A later entry sets the tutorial to 9 instead. The
//! track loader then chooses it (stage 6, `0x437270`): `0x436840`'s case 4,
//! with `0x865018` clear and `0x500AA0` true (the tutorial at 0), answers
//! `0x865598`, the scene's hash, anchored with `+0x60` on free roam's
//! `ForwardStartLine` (track 4000 forward, `0x865020` clear), where the
//! player car is put (`0x5D5FD0`). Stage 8 starts it (`0x437370`) before the
//! game flow begins, so the race control's first events find it running and
//! the tutorial's start (`0x5023F0`) waits on it; its end starts the
//! tutorial (`0x43B7A0`, `0x513BF0`).
//!
//! Its start asks Rachel's Career line `0x8000` (`0x484510` kind 9,
//! `0x5258B0`). The scene (`NIS/Scene_CareerNis1_BundleB.bun`) is 405 frames
//! of the car's and the camera's tracks with no actors; its event track's
//! two `WORLD_MESSAGE ANIM_POSITION` rows run jumbo plane 86's tree, which
//! the port does not build (a design ruling of 2026-11-02, item 31).

use crate::nis_intro::{self, Director, Plan, Prepared};
use crate::nis_select::Tables;
use crate::test_track::Marker;
use crate::world_anim::bstring_hash;

/// The scene's name (`0x78C13C`).
pub const NAME: &str = "CareerNis1";
/// Its line's request, Career class (`0x5258B0`).
pub const MASK: u32 = 0x8000;
/// Free roam's track (`0x5404A0` sets `0x89E7A0` to 4000).
pub const TRACK: u32 = 4000;
/// The markers the anchor is read from (`0x57F2D0` stage 3: a track that is
/// a multiple of 1000 reads the free roam file).
pub const MARKERS: &str = "TRACKS/ROUTESL4RA/TrackPosMarkersFreeRoam.bin";

/// `0x5404A0` and `0x436840` case 4: the session's first entry into the world
/// with the tutorial at 0 plays the scene.
pub fn wanted(first_entry: bool, tutorial_state: u32) -> bool {
    first_entry && tutorial_state == 0
}

/// The anchor, free roam's forward start line (`0x437270`, `0x5D8660`): its
/// place and angle word.
pub fn line(markers: &[Marker]) -> Option<([f32; 3], u16)> {
    nis_intro::start_line(markers, TRACK, false)
}

/// The car's place and heading at the anchor (`0x5D5FD0`): the line's place,
/// facing a quarter turn from the line as a race's car does (`0x42FC60`).
pub fn car_place(line: ([f32; 3], u16)) -> ([f32; 3], f32) {
    let word = line.1.wrapping_add(0x4000);
    (line.0, f32::from(word) / 65_536.0 * std::f32::consts::TAU)
}

/// The scene's plan out of the common index: its one `BundleB` and the
/// sidecar beside it.
pub fn plan(tables: &Tables) -> Result<Plan, String> {
    let hash = bstring_hash(NAME);
    let files = tables
        .files(hash)
        .ok_or_else(|| format!("{NAME} is not in the scene index"))?;
    let bundle = files
        .iter()
        .find(|file| file.contains("BundleB"))
        .ok_or_else(|| format!("{NAME} has no bundle"))?
        .replace('\\', "/");
    Ok(Plan {
        hash,
        scene: 0,
        // The camera group's `Track 0`.
        camera: 0,
        row: 0,
        candidates: Vec::new(),
        sidecar: bundle.replace("_BundleB.bun", "_EvtTrk.txt"),
        bundle,
        camera_for: None,
        roles: None,
    })
}

/// The whole of the load, on its thread: the index, the plan, the files.
pub fn prepare(root: &str) -> Result<Prepared, String> {
    let started = std::time::Instant::now();
    let tables = Tables::read(&format!("{root}/{}", nis_intro::COMMON_FILE))?;
    let plan = plan(&tables)?;
    let loaded = nis_intro::load(root, &plan)?;
    Ok(Prepared {
        plan,
        loaded,
        millis: started.elapsed().as_secs_f32() * 1000.0,
    })
}

/// Starts the scene's load on a thread of its own (`place` runs first on
/// it), the player's car alone, on the line `line`.
pub fn begin(
    root: String,
    line: ([f32; 3], u16),
    place: impl FnOnce() + Send + 'static,
) -> Director {
    Director::begin_prepared(1, line, move || {
        place();
        prepare(&root)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nis_bundle::game_file;
    use crate::test_track::parse_markers;

    fn tables() -> Option<Tables> {
        Tables::read(&game_file(nis_intro::COMMON_FILE)?).ok()
    }

    #[test]
    fn only_the_first_entry_at_the_tutorials_start() {
        assert!(wanted(true, 0));
        assert!(!wanted(false, 0));
        assert!(!wanted(true, 1));
        assert!(!wanted(true, 9));
    }

    /// Free roam's forward start line in Beacon Hill, and the car a quarter
    /// turn from it.
    #[test]
    fn the_anchor_is_free_roams_start_line() {
        let Some(path) = game_file(MARKERS) else {
            return;
        };
        let markers = parse_markers(&std::fs::read(path).unwrap());
        let (at, word) = line(&markers).expect("the start line");
        assert!(
            (at[0] - 1698.2).abs() < 0.1 && (at[1] + 884.2).abs() < 0.1,
            "{at:?}"
        );
        assert!((at[2] - 53.5).abs() < 0.1, "{at:?}");
        assert_eq!(word, 0xB8BE);
        let (_, heading) = car_place((at, word));
        let want = f32::from(0xF8BEu16) / 65_536.0 * std::f32::consts::TAU;
        assert!((heading - want).abs() < 1e-5);
    }

    /// The scene: one small `BundleB`, context 4, 405 frames, the car's and the camera's banks and
    /// no actors; its two world messages at frames 43 and 44 run jumbo plane
    /// 86's tree (node `0xA1672F30`, tree `0x14C26F44`, placement 26).
    #[test]
    fn careernis1_is_in_the_index() {
        let (Some(tables), Some(root)) = (tables(), game_file("GLOBAL/InGameCommon.bun")) else {
            return;
        };
        let game = root.rsplit_once("/GLOBAL").unwrap().0.to_string();
        let hash = bstring_hash(NAME);
        let plan = plan(&tables).expect("indexed");
        assert!(
            plan.bundle.ends_with("NIS/Scene_CareerNis1_BundleB.bun"),
            "{}",
            plan.bundle
        );
        let loaded = nis_intro::load(&game, &plan).expect("the scene loads");
        let header = loaded.bundle.header;
        assert_eq!(header.hash, hash);
        assert_eq!(header.context, 4);
        assert_eq!(
            [header.end_frame, header.countdown_frame, header.start_frame],
            [405; 3]
        );
        assert_eq!(loaded.bundle.banks.len(), 2);
        assert!(loaded.bundle.actors.is_empty());
        assert!(loaded.camera.is_some());
        // WORLD_MESSAGE (12) ANIM_POSITION (2) at frames 43 and 44.
        let messages: Vec<_> = loaded
            .events
            .iter()
            .map(|event| {
                (
                    event.words[0],
                    f32::from_bits(event.words[1]),
                    event.words[2],
                    event.words[3],
                )
            })
            .collect();
        assert_eq!(
            messages,
            [(12, 43.0, 2, 0xA167_2F30), (12, 44.0, 2, 0xA167_2F30)]
        );
    }
}
