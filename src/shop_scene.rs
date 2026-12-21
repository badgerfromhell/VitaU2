//! The shop scenes (item 65): the original's one in-engine cutscene for
//! entering every shop, `ShopEnter1`, and one for leaving, `ShopExit1`
//! (`tools/research-run44/GARAGE.md` section 1).
//!
//! Each is three pieces of data:
//! - the car's path, `ZPM_Car1_t` and `_q` in `NIS/Scene_<name>_BundleB.bun`,
//!   an animation bank `world_anim` reads, one key every two frames
//!   (71 keys over `ShopEnter1`'s 140; inferred);
//! - the events, `NIS/Scene_<name>_EvtTrk.txt`: the roll-up door's
//!   `DOOR_POSITION` (open or shut, over so many frames) and a car sound
//!   pattern not played here;
//! - the camera, the `0x3B210` record of `GLOBAL/InGameFreeRoam.bun` keyed by
//!   the scene's hash: shots with an eye, a look-at and a field of view, each
//!   moving from a start to an end value.
//!
//! All three are in the scene's frame: +x along the shop marker's own angle
//! H, +y a quarter turn on (towards the door and the garage), z up from the
//! road at the marker (`0x431990`, [`Frame`]). Frames count at 30 a second.

use crate::world_anim::{self, Track};

pub const ENTER: &str = "ShopEnter1";
pub const EXIT: &str = "ShopExit1";

/// The scenes', their events' and the door's frames, a second.
pub const FRAME_RATE: f32 = 30.0;
/// The car's keys: one every two frames (inferred from 71 keys over 140).
const FRAMES_PER_KEY: f32 = 2.0;
/// `0x43BC30`: a scene skips once it has run this long (`0x784260`).
pub const SKIP_AFTER: f32 = 0.5;
/// The roll-up door's track: 91 frames, played over a `DOOR_POSITION`'s
/// duration (`research-anim-light/REPORT.md` A.7).
pub const DOOR_FRAMES: f32 = 91.0;

/// The car's translation and rotation among a pose's components: bone 1's
/// `t` and `q` (`world_anim`'s layout, 12 components a bone).
const CAR_T: usize = 12 + 8;
const CAR_Q: usize = 12 + 4;

const SCENE_RECORD: u32 = 0x0003_7030;
const CAMERA_RECORD: u32 = 0x0003_B210;
const SHOT_BYTES: usize = 0x88;
const SHOTS_AT: usize = 0x28;

/// One camera shot: from `start` (a fraction of the scene) to the next
/// shot's, the eye, the look-at and the field of view (degrees) moving from
/// their first to their second value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    pub start: f32,
    pub eye: [[f32; 3]; 2],
    pub look: [[f32; 3]; 2],
    pub fov: [f32; 2],
}

/// `DOOR_POSITION target frames`, at `frame`: the door to `target` (0 shut,
/// 1 open) over `frames`, at once when that is 0.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DoorEvent {
    pub frame: f32,
    pub target: f32,
    pub frames: f32,
}

/// One scene, ready to sample.
#[derive(Clone, Debug, PartialEq)]
pub struct ShopScene {
    pub name: String,
    /// Its length in frames, the scene record's `+0x28`.
    pub frames: f32,
    car_t: Track,
    car_q: Track,
    pub shots: Vec<Shot>,
    pub doors: Vec<DoorEvent>,
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    bytes
        .get(at..at + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn f32_at(bytes: &[u8], at: usize) -> Option<f32> {
    u32_at(bytes, at).map(f32::from_bits)
}

/// Every chunk `want` in a chunk tree, as payloads.
fn chunks<'a>(bytes: &'a [u8], want: u32) -> Vec<&'a [u8]> {
    fn visit<'a>(bytes: &'a [u8], start: usize, end: usize, want: u32, out: &mut Vec<&'a [u8]>) {
        let mut at = start;
        while at + 8 <= end {
            let (Some(id), Some(size)) = (u32_at(bytes, at), u32_at(bytes, at + 4)) else {
                return;
            };
            let size = size as usize;
            if size > end - at - 8 {
                return;
            }
            if id == want {
                out.push(&bytes[at + 8..at + 8 + size]);
            }
            if id & 0x8000_0000 != 0 {
                visit(bytes, at + 8, at + 8 + size, want, out);
            }
            at += 8 + size;
        }
    }
    let mut out = Vec::new();
    visit(bytes, 0, bytes.len(), want, &mut out);
    out
}

/// A number the event file writes, `21.0f` or `35.0`.
fn number(token: &str) -> Option<f32> {
    token.trim_end_matches(['f', 'F']).parse().ok()
}

/// The door's events out of an event track's text.
pub fn door_events(text: &str) -> Vec<DoorEvent> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        let Some(rest) = line.strip_prefix("EVENT:") else {
            continue;
        };
        let tokens: Vec<&str> = rest.split_whitespace().collect();
        if let [time, "WORLD_MESSAGE", "DOOR_POSITION", target, frames, ..] = tokens.as_slice() {
            if let (Some(frame), Some(target), Some(frames)) =
                (number(time), number(target), number(frames))
            {
                out.push(DoorEvent {
                    frame,
                    target,
                    frames,
                });
            }
        }
    }
    out.sort_by(|a, b| a.frame.total_cmp(&b.frame));
    out
}

/// The camera's shots for the scene hashed `hash` out of
/// `InGameFreeRoam.bun`.
pub fn camera_shots(freeroam: &[u8], hash: u32) -> Vec<Shot> {
    let Some(record) = chunks(freeroam, CAMERA_RECORD)
        .into_iter()
        .find(|record| u32_at(record, 0) == Some(hash))
    else {
        return Vec::new();
    };
    let count = record
        .get(0x18..0x1A)
        .map_or(0, |b| u16::from_le_bytes([b[0], b[1]]) as usize);
    (0..count)
        .filter_map(|index| {
            let at = SHOTS_AT + SHOT_BYTES * index;
            let f = |offset: usize| f32_at(record, at + offset);
            let v = |offset: usize| Some([f(offset)?, f(offset + 4)?, f(offset + 8)?]);
            Some(Shot {
                start: f(0x0C)?,
                eye: [v(0x18)?, v(0x24)?],
                look: [v(0x30)?, v(0x3C)?],
                fov: [f(0x48)?, f(0x4C)?],
            })
        })
        .collect()
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|axis| lerp(a[axis], b[axis], t))
}

impl ShopScene {
    /// The scene called `name` from its bundle, its event track's text and
    /// `InGameFreeRoam.bun`.
    pub fn parse(name: &str, bundle: &[u8], events: &str, freeroam: &[u8]) -> Result<Self, String> {
        let (mut tracks, _skipped) = world_anim::Scene::bank_tracks(bundle)?;
        let car_t = tracks
            .remove("ZPM_Car1_t")
            .ok_or_else(|| format!("{name}: no ZPM_Car1_t"))?;
        let car_q = tracks
            .remove("ZPM_Car1_q")
            .ok_or_else(|| format!("{name}: no ZPM_Car1_q"))?;
        let frames = chunks(bundle, SCENE_RECORD)
            .first()
            .and_then(|record| u32_at(record, 0x28))
            .filter(|frames| *frames > 0)
            .ok_or_else(|| format!("{name}: no scene record"))? as f32;
        Ok(Self {
            name: name.to_string(),
            frames,
            car_t,
            car_q,
            shots: camera_shots(freeroam, world_anim::bstring_hash(name)),
            doors: door_events(events),
        })
    }

    pub fn seconds(&self) -> f32 {
        self.frames / FRAME_RATE
    }

    /// The car at `t` seconds in, in the scene's frame: its position and its
    /// yaw (radians from +x). The path's last key holds.
    pub fn car(&self, t: f32) -> ([f32; 3], f32) {
        let key = (t.max(0.0) * FRAME_RATE / FRAMES_PER_KEY)
            .min(self.car_t.keys().saturating_sub(1) as f32);
        let p = |c: usize| self.car_t.value(CAR_T + c, key).unwrap_or(0.0);
        let q = |c: usize| self.car_q.value(CAR_Q + c, key).unwrap_or(0.0);
        // A turn about z only: (0, 0, z, w).
        let yaw = 2.0 * q(2).atan2(q(3));
        ([p(0), p(1), p(2)], yaw)
    }

    /// The camera at `t` seconds in, in the scene's frame: eye, look-at and
    /// field of view in degrees. Each shot moves linearly from its start to
    /// the next shot's (its two ease values are not read).
    pub fn camera(&self, t: f32) -> Option<([f32; 3], [f32; 3], f32)> {
        let fraction = (t / self.seconds().max(1e-3)).clamp(0.0, 1.0);
        let index = self
            .shots
            .iter()
            .rposition(|shot| shot.start <= fraction + 1e-6)?;
        let shot = &self.shots[index];
        let end = self.shots.get(index + 1).map_or(1.0, |next| next.start);
        let u = ((fraction - shot.start) / (end - shot.start).max(1e-6)).clamp(0.0, 1.0);
        Some((
            lerp3(shot.eye[0], shot.eye[1], u),
            lerp3(shot.look[0], shot.look[1], u),
            lerp(shot.fov[0], shot.fov[1], u),
        ))
    }

    /// The door at `t` seconds in: 0 shut, 1 open.
    pub fn door(&self, t: f32) -> f32 {
        let frame = t.max(0.0) * FRAME_RATE;
        let mut position = self.doors.first().map_or(0.0, |event| {
            if event.frames <= 0.0 {
                event.target
            } else {
                1.0 - event.target
            }
        });
        for event in &self.doors {
            if frame < event.frame {
                break;
            }
            let done = if event.frames <= 0.0 {
                1.0
            } else {
                ((frame - event.frame) / event.frames).clamp(0.0, 1.0)
            };
            position = lerp(position, event.target, done);
        }
        position
    }
}

/// The scene's frame in the world: `origin` the shop's marker, `angle` its
/// own angle H in radians (the runtime's `shops::Marker::heading` is H plus
/// a quarter turn, the way out of the door).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub origin: [f32; 3],
    pub angle: f32,
}

impl Frame {
    /// From a shop's exit marker.
    pub fn at_marker(position: [f32; 3], heading: f32) -> Self {
        Self {
            origin: position,
            angle: heading - std::f32::consts::FRAC_PI_2,
        }
    }

    pub fn point(&self, p: [f32; 3]) -> [f32; 3] {
        let (sin, cos) = self.angle.sin_cos();
        [
            self.origin[0] + cos * p[0] - sin * p[1],
            self.origin[1] + sin * p[0] + cos * p[1],
            self.origin[2] + p[2],
        ]
    }

    pub fn yaw(&self, yaw: f32) -> f32 {
        yaw + self.angle
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOT: &str = "../nfsu2";

    fn scene(name: &str) -> Option<ShopScene> {
        let bundle = std::fs::read(format!("{ROOT}/NIS/Scene_{name}_BundleB.bun")).ok()?;
        let events = std::fs::read_to_string(format!("{ROOT}/NIS/Scene_{name}_EvtTrk.txt")).ok()?;
        let freeroam = std::fs::read(format!("{ROOT}/GLOBAL/InGameFreeRoam.bun")).ok()?;
        Some(ShopScene::parse(name, &bundle, &events, &freeroam).expect(name))
    }

    /// The two scenes as `GARAGE.md` 1.4 reads them: lengths, the car's
    /// start and end, the shots and the door.
    #[test]
    fn the_scenes_are_the_datas() {
        let (Some(enter), Some(exit)) = (scene(ENTER), scene(EXIT)) else {
            return;
        };
        assert_eq!(enter.frames, 140.0);
        assert_eq!(exit.frames, 120.0);
        let close = |a: f32, b: f32, tolerance: f32| (a - b).abs() < tolerance;
        let (start, yaw) = enter.car(0.0);
        assert!(
            close(start[0], 1.97, 0.02) && close(start[1], -5.23, 0.02),
            "{start:?}"
        );
        assert!(close(yaw.to_degrees(), 151.0, 0.5), "{}", yaw.to_degrees());
        let (end, yaw) = enter.car(enter.seconds());
        assert!(
            close(end[0], 0.93, 0.02) && close(end[1], 6.16, 0.02),
            "{end:?}"
        );
        assert!(close(yaw.to_degrees(), 76.8, 0.5), "{}", yaw.to_degrees());
        let (out, yaw) = exit.car(exit.seconds());
        assert!(
            close(out[0], 0.04, 0.02) && close(out[1], -4.78, 0.02),
            "{out:?}"
        );
        assert!(close(yaw.to_degrees(), -90.6, 0.5), "{}", yaw.to_degrees());
        assert_eq!(enter.shots.len(), 2);
        assert_eq!(exit.shots.len(), 3);
        let (eye, _, fov) = enter.camera(0.0).unwrap();
        assert!(
            close(eye[2], 21.2, 0.1) && close(fov, 60.0, 0.1),
            "{eye:?} {fov}"
        );
        // The door: shut, opening from 0.7 s over 4.67 s; open, shut from
        // 1.33 s over 2.33 s.
        assert_eq!(enter.door(0.5), 0.0);
        assert!(close(enter.door(0.7 + 140.0 / 60.0), 0.5, 0.01));
        assert_eq!(exit.door(1.0), 1.0);
        assert_eq!(exit.door(4.0), 0.0);
    }

    /// Where the exit leaves the car at the player's garage, `GARAGE.md`
    /// 3: (652.1, -99.7) facing -41.5 degrees.
    #[test]
    fn the_exit_leaves_the_car_at_the_crib_where_the_original_does() {
        let (Some(exit), Ok(globalb), Ok(markers)) = (
            scene(EXIT),
            std::fs::read(format!("{ROOT}/GLOBAL/GLOBALB.BUN")),
            std::fs::read(format!(
                "{ROOT}/TRACKS/ROUTESL4RA/TrackPosMarkersFreeRoam.bin"
            )),
        ) else {
            return;
        };
        let shops = crate::shops::parse_shops(&globalb);
        let crib = shops
            .iter()
            .find(|shop| shop.name == "CRIB_1")
            .expect("CRIB_1");
        let marker = crate::shops::parse_markers(&markers)
            .into_iter()
            .find(|marker| marker.hash == crib.hash)
            .expect("the crib's marker");
        let frame = Frame::at_marker(marker.position, marker.heading);
        let (end, yaw) = exit.car(exit.seconds());
        let world = frame.point(end);
        assert!(
            (world[0] - 652.1).abs() < 0.2 && (world[1] + 99.7).abs() < 0.2,
            "{world:?}"
        );
        let degrees = frame.yaw(yaw).to_degrees();
        let wrapped = (degrees + 540.0).rem_euclid(360.0) - 180.0;
        assert!((wrapped + 41.5).abs() < 1.0, "{wrapped}");
    }
}
