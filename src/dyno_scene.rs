//! The dyno's two scenes (N8 of `tools/research-next/NEXT.md`,
//! `n8_scene_join_spec.json`, `n8_reset_spec.json`): `DynoEnter`, which
//! brings the car into the dyno room, and `DynoExit`, which takes it out
//! (`0x436840` cases 0 and 1, `0x45B0C0` states 11 and 9). They are O7's
//! scenes (`nis_intro`) in context 2: one bundle each
//! (`NIS/Scene_DynoEnter_BundleB.bun`, 280 frames; `Scene_DynoExit_BundleB.bun`,
//! 180), the car's `ZPM_Car1_q` and `_t` tracks, the camera's `Track 0` in
//! `GLOBAL/InGameRace.bun` and the event sidecar. Both stand on track
//! 4706's `ForwardStartLine` marker (`dyno::anchor`) with the ground's
//! height there for the origin, the installed intros' flags `(1, 0, 0)`
//! (`nis_cars::Anchor::at`).
//!
//! **The key.** `0x436840` zeroes its four outputs; on track 4706 (`0x1262`)
//! case 0 returns none while `0x865014` is set, else the override key
//! `0x865028` with its auxiliary `0x86502C` if there is one, else
//! `bStringHash("DynoEnter")`; case 1 the same with `0x865030`/`0x865034`
//! and `DynoExit`. The runtime has no overrides, so the key is the hash.
//!
//! **The end.** `0x435950` finds the scene ready at its elapsed time
//! strictly past the end (`dyno_run::scene_ready`), as the lifecycle is
//! over at `>`.
//! Both scenes have their start, end and countdown frames equal, so the
//! frame the camera reaches 1 and the frame the cars are let go are that
//! frame, and `nis_intro::Director`'s release is the poll's.
//!
//! Not built: the three spotlight quaternion tracks each bundle holds drive
//! nothing (no `0x37040` actor binds them, and the three `XV_PLANEC_2A_00`
//! planes of Region G's world animation are other nodes, item 31), and the
//! event sidecar's one `CAR_AUDIO_PATTERN` (time 0, pattern 1 on entering,
//! 2 on leaving) plays no sound.

use crate::nis_intro::{self, Director, Plan, Prepared};
use crate::nis_select::Tables;
use crate::world_anim::bstring_hash;

/// Track 4706's selector key (`0x1262`).
pub const TRACK: u32 = 4706;

/// The two scenes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    Enter,
    Exit,
}

impl Which {
    /// The scene's name, `0x78637C` and `0x786370`.
    pub fn name(self) -> &'static str {
        match self {
            Which::Enter => "DynoEnter",
            Which::Exit => "DynoExit",
        }
    }

    /// `0x43DB50`: its key.
    pub fn hash(self) -> u32 {
        bstring_hash(self.name())
    }
}

/// `0x436840` on track 4706: the four outputs for a case. `disabled` is
/// `0x865014`; `override_key` and `override_aux` the case's pair (`0x865028`
/// and `0x86502C` for entering, `0x865030` and `0x865034` for leaving).
pub fn selector(which: Which, disabled: u32, override_key: u32, override_aux: u32) -> [u32; 4] {
    if disabled != 0 {
        return [0; 4];
    }
    if override_key != 0 {
        return [override_key, override_aux, 0, 0];
    }
    [which.hash(), 0, 0, 0]
}

/// The scene's plan out of the common index: its one `BundleB` and the
/// sidecar beside it.
pub fn plan(tables: &Tables, which: Which) -> Result<Plan, String> {
    let hash = selector(which, 0, 0, 0)[0];
    let files = tables
        .files(hash)
        .ok_or_else(|| format!("{} is not in the scene index", which.name()))?;
    let bundle = files
        .iter()
        .find(|file| file.contains("BundleB"))
        .ok_or_else(|| format!("{} has no bundle", which.name()))?
        .replace('\\', "/");
    let sidecar = bundle.replace("_BundleB.bun", "_EvtTrk.txt");
    Ok(Plan {
        hash,
        scene: 0,
        // The camera group's `Track 0`.
        camera: 0,
        row: 0,
        candidates: Vec::new(),
        bundle,
        sidecar,
        camera_for: None,
        roles: None,
    })
}

/// The whole of the load, on its thread: the index, the plan, the files.
pub fn prepare(root: &str, which: Which) -> Result<Prepared, String> {
    let started = std::time::Instant::now();
    let tables = Tables::read(&format!("{root}/{}", nis_intro::COMMON_FILE))?;
    let plan = plan(&tables, which)?;
    let loaded = nis_intro::load(root, &plan)?;
    Ok(Prepared {
        plan,
        loaded,
        millis: started.elapsed().as_secs_f32() * 1000.0,
    })
}

/// Starts a scene's load on a thread of its own (`place` runs first on it),
/// to play on the line `line`: the dyno's anchor marker's place and angle
/// word.
pub fn begin(
    root: String,
    which: Which,
    line: ([f32; 3], u16),
    place: impl FnOnce() + Send + 'static,
) -> Director {
    Director::begin_prepared(1, line, move || {
        place();
        prepare(&root, which)
    })
}

/// The anchor marker's place and angle word out of the track's markers.
pub fn line(markers: &[crate::test_track::Marker]) -> Option<([f32; 3], u16)> {
    let marker = crate::dyno::anchor(markers)?;
    let word = (marker.angle / std::f32::consts::TAU * 65_536.0).round() as i64;
    Some((marker.position, (word & 0xFFFF) as u16))
}
