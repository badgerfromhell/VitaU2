//! The race intro as the runtime plays it (item 157, research note O7).
//!
//! Before a career race the original plays a scene: a camera flies round the
//! grid while the cars drive to their slots on authored tracks, and then the
//! countdown starts. The pieces:
//!
//! - [`plan`]: which scene the race asks for (`nis_select`, `0x436840`
//!   case 0, an offline race's selector; none with Crowd Off);
//! - [`load`]: its files, read off the main thread (`nis_bundle`): the
//!   scene's header and animation banks, the camera track, the event rows;
//! - [`Intro`]: the playing scene (`nis_scene`): each frame it moves the
//!   clock, puts the cars on their tracks (`nis_cars`), evaluates the camera
//!   (`nis_camera`) and ticks the events (`nis_events`). The camera is the
//!   scene's until the clock passes the start, the cars follow their tracks
//!   until then, and the frame the HUD is released the race may count down.
//!   Past that the scene goes on to its end (`scene + 0x34`, the full
//!   cleanup end; or the player's car above 40 m/s, `0x43B4E0`) with only
//!   its events, under the countdown and the race's first seconds;
//! - the events' actions go through `nis_actions` (N49): the scene car is
//!   the race's car its slot holds (`0x827BA8`), the effects and the car's
//!   sound go to the race, the rest is counted.
//!
//! The cars follow their tracks on the original's scripted mover
//! (`nis_mover`, I4): each frame's [`CarTarget`] with its controller's
//! count, the scene's brake lock, burnout and torque rows on the mover.
//!
//! The skinned actors (N68, `nis_actors`, `nis_actor_mesh`): the scene's
//! records bound to their skeletons and tracks on the loader's thread
//! with the solids and the textures their ranges name; each frame their
//! clocks advance with the scene's, their poses are evaluated and their
//! skin matrices made, and [`Intro::actor_draws_into`] hands the runtime each
//! actor's ranges skinned on the CPU in the actor's own space with the
//! entity's world matrix (the record's through the scene's anchor, the
//! ground's height under bone 1 at the first frame, `0x437EA7`), which
//! the opaque pass draws through the textured array path under the
//! world's matrix. The textures are the scene bundle's packs, decoded on
//! the loader's thread and uploaded by the runtime
//! ([`Director::take_actor_textures`]).
//!
//! With them the view gate (`0x61D150`), the `CHARACTERSHADOW` quads and
//! the flag girls' hand flares; the screen flash is `screen_fx`'s and the
//! cars' hydraulics `car_hydraulics`', from what `nis_actions` hands out.
//!
//! Not built: the world messages (counted, `nis_actions`); of the actors,
//! the velocity, the admission's two-player gate and, by a ruling, the
//! worldbone effect's harmonic light (they draw at the texel). No key of a
//! race intro's camera asks for a constraint against the world or the cars
//! (they are the instant replay's, `replay_shots`).

use crate::nis_actions::{self, Actions};
use crate::nis_actor_mesh::{self, ActorMesh};
use crate::nis_actors::{self, Actors, Skeleton};
use crate::nis_bundle::{read_chunks, SceneBundle};
use crate::nis_camera::{
    car_matrix, evaluate, find_group, parse_groups, CamTrack, Group, Inputs, View,
};
use crate::nis_cars::{
    by_role, place, Anchor, Controller, Matrix, Placement, Slot, IDENTITY, SLOTS,
};
use crate::nis_events::{self, Env, Event};
use crate::nis_frames::{Node, Track};
use crate::nis_scene::{activate, CarMode, Scene, Tick};
use crate::nis_select::{select_normal, NormalBranch, NormalGates, RaceCar, Request, Tables};
use crate::test_track::{Kind, Marker};

/// The camera file of the races, and the shared selector file.
pub const RACE_FILE: &str = "GLOBAL/InGameRace.bun";
pub const COMMON_FILE: &str = "GLOBAL/InGameCommon.bun";

/// What a race tells the selector.
#[derive(Clone, Debug)]
pub struct RaceRequest {
    /// The race's cars: the player first, then the opponents in the order
    /// they were made. A car's role is its slot on the grid plus one
    /// (`race_grid`, `0x5264A0`).
    pub cars: Vec<RaceCar>,
    pub track: i32,
    /// The track record's class byte (`+0xF6`).
    pub track_class: i32,
    pub backward: bool,
    /// The generator's state for the pick (the runtime's: the original's
    /// `0x7EA624`, `0x43C1C0`, moves with everything else that draws).
    pub seed: u32,
    /// Crowd (`g_CrowdEnable`, `0x870CD0`, read by `0x5BF6D0`): Off, an
    /// offline race asks for no scene at all (`0x436840` case 0).
    pub crowd: bool,
    /// The event's SUV byte (`0x863470`, `+0x0D`): an SUV race takes only
    /// `IntroNis08` and `IntroNis12` (`0x42FE00`).
    pub suv: bool,
    /// The player's car's hydraulics level (its `+0x581`): `IntroNis15`
    /// for a player of role 2 needs it over 1 (`0x42FD60`).
    pub hydraulics: u8,
}

/// The scene chosen and why.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub hash: u32,
    /// `IntroNis08`'s number.
    pub scene: u32,
    pub camera: u32,
    pub row: usize,
    /// The rows that were eligible.
    pub candidates: Vec<usize>,
    /// The scene's bundle, relative to the game's root.
    pub bundle: String,
    pub sidecar: String,
    /// The local human the camera was chosen for.
    pub camera_for: Option<usize>,
    /// The scene's own slots for the race's cars, each car's plus one (a
    /// race-end scene's, `0x4328B0` context 1, `nis_ending::roles`); `None`
    /// for the roles the director was begun with.
    pub roles: Option<Vec<i8>>,
}

/// The track record's class byte, `+0xF6` of the `0x34201` row whose
/// number is at `+0x8A` (`0x431F10` reads it).
pub fn track_class(globalb: &[u8], track: i16) -> Option<i8> {
    const CHUNK: u32 = 0x0003_4201;
    const BYTES: usize = 0x128;
    let mut at = 0usize;
    while at + 8 <= globalb.len() {
        let id = u32::from_le_bytes(globalb.get(at..at + 4)?.try_into().ok()?);
        let size = u32::from_le_bytes(globalb.get(at + 4..at + 8)?.try_into().ok()?) as usize;
        let payload = at + 8;
        let next = payload.checked_add(size)?;
        if next > globalb.len() {
            return None;
        }
        if id == CHUNK {
            return (payload..next.saturating_sub(BYTES - 1))
                .step_by(BYTES)
                .find_map(|record| {
                    let number = i16::from_le_bytes(
                        globalb.get(record + 0x8A..record + 0x8C)?.try_into().ok()?,
                    );
                    (number == track).then(|| globalb.get(record + 0xF6).map(|&b| b as i8))?
                });
        }
        at = next;
    }
    None
}

/// Which scene the race asks for, or why none (the log's words).
///
/// An offline race is request kind 0 (`0x437160`: kind 3 is only a
/// network session's, `0x5F00F0` on `0x89CF48`; the port has none), so
/// the normal selector picks (`0x436840` case 0): with Crowd On, one of
/// the 42 rows its track's direction filter (`0x430070`) and the gates
/// (`0x42FE00`) let by, at random (`0x43C1C0`), the row's own camera;
/// with Crowd Off, none. `0x865014` and the override `0x865028` are the
/// original's debug globals, never set by its menus: neither is kept.
pub fn plan(tables: &Tables, request: &RaceRequest) -> Result<Plan, String> {
    let ask = Request {
        cars: &request.cars,
        track: request.track,
        track_class: request.track_class,
        param3: if request.backward { 2 } else { 1 },
        seed: request.seed,
        enabled: request.crowd,
    };
    let gates = NormalGates {
        players: 1,
        event_suv: Some(i32::from(request.suv)),
        player_role: request.cars.first().map_or(1, |car| car.role as u8),
        tuning: request.hydraulics,
    };
    let picked = select_normal(tables, &ask, false, 0, 0, &gates);
    let Some(pick) = picked.pick else {
        if picked.branch == NormalBranch::PlaybackDisabled {
            return Err("no scene: Crowd is Off (0x5BF6D0)".to_string());
        }
        return Err(format!(
            "no scene: {} cars on track {} (class {}, {}{}) fit none of the {} rows",
            request.cars.len(),
            request.track,
            request.track_class,
            if request.backward {
                "backward"
            } else {
                "forward"
            },
            if request.suv { ", SUV" } else { "" },
            tables.normal.len()
        ));
    };
    let scene = tables
        .scene_number(pick.hash)
        .ok_or_else(|| format!("scene {:#010X} is not in the index", pick.hash))?;
    let files = tables
        .files(pick.hash)
        .ok_or_else(|| format!("scene {:#010X} is not in the index", pick.hash))?;
    let bundle = files
        .iter()
        .find(|file| file.contains("BundleB"))
        .ok_or("the scene has no bundle")?
        .replace('\\', "/");
    let sidecar = bundle.replace("_BundleB.bun", "_EvtTrk.txt");
    Ok(Plan {
        hash: pick.hash,
        scene,
        camera: u32::from(pick.camera),
        row: pick.row,
        candidates: pick.candidates,
        bundle,
        sidecar,
        camera_for: pick.camera_for,
        roles: None,
    })
}

/// What the load gives the scene.
pub struct Loaded {
    pub bundle: SceneBundle,
    /// The scene's camera track, the plan's `Track <n>`.
    pub camera: Option<CamTrack>,
    /// The expanded and sorted event records.
    pub events: Vec<Event>,
    pub bytes: usize,
    /// The actors (N68): the records bound, the solids they name and the
    /// textures those use, decoded.
    pub actors: Option<Actors>,
    pub global_skeletons: Vec<Skeleton>,
    pub solids: Vec<ActorMesh>,
    pub textures: Vec<(u32, crate::world_texture_decode::DecodedWorldTexture)>,
    /// The actors' load for the log.
    pub actor_note: String,
}

/// Reads a plan's files: the bundle's header and banks, the camera
/// container of `InGameRace.bun` and the event rows.
pub fn load(root: &str, plan: &Plan) -> Result<Loaded, String> {
    let bundle = SceneBundle::read(&format!("{root}/{}", plan.bundle))?;
    let mut bytes = 0usize;
    let race = read_chunks(&format!("{root}/{RACE_FILE}"), &[0x8003_B201])?;
    let camera = race.into_iter().next().and_then(|(id, body)| {
        bytes += body.len();
        let mut whole = Vec::with_capacity(body.len() + 8);
        whole.extend_from_slice(&id.to_le_bytes());
        whole.extend_from_slice(&(body.len() as u32).to_le_bytes());
        whole.extend_from_slice(&body);
        let groups = parse_groups(&whole);
        find_group(&groups, bundle.header.hash)
            .and_then(|group: &Group| group.track(plan.camera))
            .cloned()
    });
    let events = match std::fs::read(format!("{root}/{}", plan.sidecar)) {
        Ok(raw) => {
            bytes += raw.len();
            let text: String = raw.iter().map(|&b| char::from(b)).collect();
            nis_events::load(&text)
        }
        Err(_) => Vec::new(),
    };
    // The actors (N68): bound, their solids and textures read off the
    // same bundle; a failure leaves the scene without them, logged.
    let (actors, global_skeletons, solids, textures, actor_note) =
        match load_actors(root, &plan.bundle, &bundle) {
            Ok((actors, global, solids, textures, note)) => {
                bytes += solids
                    .iter()
                    .map(|s| 60 * s.vertices.len() + 2 * s.indices.len())
                    .sum::<usize>();
                (Some(actors), global, solids, textures, note)
            }
            Err(error) => (
                None,
                Vec::new(),
                Vec::new(),
                Vec::new(),
                format!("no actors: {error}"),
            ),
        };
    Ok(Loaded {
        bytes: bytes
            + bundle
                .banks
                .iter()
                .map(|bank| bank.data.len())
                .sum::<usize>(),
        bundle,
        camera,
        events,
        actors,
        global_skeletons,
        solids,
        textures,
        actor_note,
    })
}

/// The scene's actors off its bundle (`0x435FC0`, N68): every record
/// bound to its skeleton (the scene's, or `GLOBALB.BUN`'s `ROOT`) and
/// tracks, the solids the records name (`0x80134000`), and the textures
/// their ranges use out of the bundle's packs, decoded.
fn load_actors(
    root: &str,
    bundle_path: &str,
    bundle: &SceneBundle,
) -> Result<
    (
        Actors,
        Vec<Skeleton>,
        Vec<ActorMesh>,
        Vec<(u32, crate::world_texture_decode::DecodedWorldTexture)>,
        String,
    ),
    String,
> {
    let global_banks = SceneBundle::skeleton_banks(&format!("{root}/GLOBAL/GLOBALB.BUN"))?;
    let mut global = Vec::new();
    for bank in &global_banks {
        global.extend(Skeleton::from_bank(bank)?);
    }
    let actors = Actors::bind(bundle, &global)?;
    let path = format!("{root}/{bundle_path}");
    let wanted: std::collections::HashSet<u32> =
        actors.records.iter().map(|r| r.solid_hash).collect();
    let mut solids = Vec::new();
    for (_, offset, body) in
        crate::nis_bundle::read_chunks_placed(&path, &[nis_actor_mesh::CHUNK_SOLIDS])?
    {
        solids.extend(
            nis_actor_mesh::solids_placed(offset, &body)
                .into_iter()
                .filter(|solid| wanted.contains(&solid.hash)),
        );
    }
    let mut texture_hashes: std::collections::BTreeSet<u32> = solids
        .iter()
        .flat_map(|solid| {
            solid.runs.iter().filter_map(|run| {
                solid
                    .texture_hashes
                    .get(usize::from(run.texture_index))
                    .copied()
            })
        })
        .collect();
    texture_hashes.insert(CHARACTER_SHADOW);
    let mut textures = Vec::new();
    let mut missing = 0;
    for (_, pack) in read_chunks(&path, &[0xB330_0000])? {
        // The parser wants the chunk with its header.
        let mut whole = Vec::with_capacity(pack.len() + 8);
        whole.extend_from_slice(&0xB330_0000u32.to_le_bytes());
        whole.extend_from_slice(&(pack.len() as u32).to_le_bytes());
        whole.extend_from_slice(&pack);
        let Ok(tpk) = crate::world_tpk::parse_world_tpk(&whole) else {
            continue;
        };
        for &hash in &texture_hashes {
            if textures.iter().any(|(h, _)| *h == hash) {
                continue;
            }
            if let Some(entry) = tpk.entry(hash) {
                match crate::world_texture_decode::decode_world_texture(&whole, &tpk, entry) {
                    Ok(decoded) => textures.push((hash, decoded)),
                    Err(_) => missing += 1,
                }
            }
        }
    }
    let bound = actors.controllers.iter().flatten().count();
    let note = format!(
        "{} actors ({bound} bound), {} skeletons, {} solids, {} of {} textures{}",
        actors.records.len(),
        actors.skeletons.len(),
        solids.len(),
        textures.len(),
        texture_hashes.len(),
        if missing > 0 {
            format!(", {missing} undecoded")
        } else {
            String::new()
        }
    );
    Ok((actors, global, solids, textures, note))
}

/// One actor's draw for a frame: its entity's world matrix and its runs
/// in [`ActorDraws::runs`].
#[derive(Clone, Debug, PartialEq)]
pub struct ActorDraw {
    pub entity: Matrix,
    pub runs: std::ops::Range<usize>,
}

/// A frame's actor draws, kept from frame to frame so the skinning
/// allocates nothing once its buffers have grown (item 62): each drawn
/// actor, each run's texture hash and its triangles' span of `vertices`
/// (x, y, z, u, v in the actor's space).
#[derive(Clone, Debug, Default)]
pub struct ActorDraws {
    pub draws: Vec<ActorDraw>,
    pub runs: Vec<(u32, std::ops::Range<usize>)>,
    pub vertices: Vec<[f32; 5]>,
    scratch: Vec<[f32; 4]>,
    /// The bound actors the view gate left out this frame.
    pub culled: usize,
}

impl ActorDraws {
    pub fn clear(&mut self) {
        self.draws.clear();
        self.runs.clear();
        self.vertices.clear();
        self.culled = 0;
    }

    /// A draw's runs: each texture hash and its triangles.
    pub fn runs_of<'a>(
        &'a self,
        draw: &ActorDraw,
    ) -> impl Iterator<Item = (u32, &'a [[f32; 5]])> + 'a {
        self.runs
            .get(draw.runs.clone())
            .unwrap_or(&[])
            .iter()
            .map(|(hash, span)| (*hash, self.vertices.get(span.clone()).unwrap_or(&[])))
    }
}

/// The bone the original's view gate places an actor by (`0x61D150`: the
/// cull matrix composed with the skin's second matrix, bone 1).
const CULL_BONE: usize = 1;
/// Ours: the bind-pose sphere grown for the pose's reach, so the gate
/// never leaves out an actor the original's box test would draw.
const CULL_SLACK: f32 = 1.5;
const CULL_MARGIN: f32 = 0.5;

/// A scene's actors in play.
struct ActorPlay {
    actors: Actors,
    global: Vec<Skeleton>,
    solids: Vec<ActorMesh>,
    /// Each record's entity world matrix, the record's through the anchor,
    /// and its ground's height as smoothed so far ([`ground_step`]).
    entities: Vec<Matrix>,
    grounds: Vec<Option<f32>>,
    /// Each actor's shadow quad this frame, world-space corners.
    shadows: Vec<Option<[[f32; 3]; 4]>>,
    /// Each record's solid in `solids`, its bind-pose sphere and each run's
    /// vertex span, found once at the load.
    record_solid: Vec<Option<usize>>,
    spheres: Vec<Option<([f32; 3], f32)>>,
    spans: Vec<Vec<Option<(usize, usize)>>>,
    /// Each actor's hierarchy and skin matrices this frame, made once in
    /// the step for the shadow, the ground and the draw (empty where the
    /// actor has no pose).
    hierarchy: Vec<Vec<Matrix>>,
    skin: Vec<Vec<Matrix>>,
}

/// The start line a race's scene is set on: the forward or backward start
/// line's marker (`0x431990`'s installed flags), its place and angle word.
pub fn start_line(markers: &[Marker], track: u32, backward: bool) -> Option<([f32; 3], u16)> {
    let wanted = if backward {
        Kind::BackwardStartLine
    } else {
        Kind::ForwardStartLine
    };
    markers
        .iter()
        .find(|marker| marker.track == track && marker.kind == wanted)
        .map(|marker| {
            let word = (marker.angle / std::f32::consts::TAU * 65_536.0).round() as i64;
            (marker.position, (word & 0xFFFF) as u16)
        })
}

/// One car's place from its track.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CarPose {
    /// The car in the race: 0 the player, then the opponents by grid slot.
    pub car: usize,
    pub xy: [f32; 2],
    /// The heading word (`0x43E6D0`), from +x toward +y.
    pub yaw: u16,
}

impl CarPose {
    /// The heading in radians.
    pub fn heading(&self) -> f32 {
        f32::from(self.yaw) / 65_536.0 * std::f32::consts::TAU
    }
}

/// One car's target this frame as `0x4309D0` hands it to the car's mover
/// (`nis_mover`): its track's place and heading word, and the controller's
/// tick count before this frame's (`0x827BA4`): 0 teleports the car
/// (`0x5FBD60`), past 3 the push is an impulse.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CarTarget {
    pub pose: CarPose,
    pub count: u32,
}

/// What a frame of the intro gives the race.
#[derive(Clone, Debug)]
pub struct Step {
    /// The scene's camera, while the clock is within the start.
    pub camera: Option<View>,
    /// The cars the tracks moved this frame.
    pub poses: Vec<CarPose>,
    /// The same, with each controller's count, for the cars' mover.
    pub targets: Vec<CarTarget>,
    pub tick: Tick,
    /// The HUD was released this frame: the race counts down from here.
    pub released: bool,
    /// What the events asked of the race this frame.
    pub actions: nis_actions::Frame,
}

/// What the events asked for, for the log.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub records: usize,
    pub actions: usize,
    pub reissued: usize,
}

/// A playing scene.
pub struct Intro {
    pub plan: Plan,
    pub scene: Scene,
    camera: Option<CamTrack>,
    anchor: Anchor,
    slots: [Slot; SLOTS],
    controllers: [Option<Controller>; SLOTS],
    events: nis_events::Track,
    env: Env,
    pub actions: Actions,
    /// A skip's replayed actions, handed over with the next step's.
    replayed: Option<nis_actions::Frame>,
    pub tally: Tally,
    /// The race's countdown interval this scene sets (`race + 0xC`).
    pub countdown_interval: Option<f32>,
    /// The cars' last placements, by slot.
    last: [Option<Placement>; SLOTS],
    player: Matrix,
    /// The bytes the load read.
    pub bytes: usize,
    /// The skinned actors (N68).
    actors: Option<ActorPlay>,
    pub actor_note: String,
}

fn node_track(bundle: &SceneBundle, name: &str) -> Option<Track> {
    let (bank, at) = bundle.track(name)?;
    Node::parse(bank, at).ok().map(Track::new)
}

impl Intro {
    /// The scene `loaded` on the start line `line` (its place, its angle
    /// word, and the ground's height there), with the race's `cars`: each
    /// car's role is its place plus one. `voiced` is, by race car, which
    /// have an engine voice to play the scene's sound control.
    pub fn new(
        plan: Plan,
        loaded: Loaded,
        line: ([f32; 2], u16, f32),
        cars: usize,
        voiced: [bool; 8],
    ) -> Intro {
        let roles: Vec<i8> = (0..cars).map(|i| i as i8 + 1).collect();
        Self::with_roles(plan, loaded, line, &roles, voiced)
    }

    /// The same with each race car's role (`race_grid`, the descriptor's
    /// `+3`, its grid slot plus one), the player's first: scene car `n` is
    /// the race's car of role `n` (`0x4328B0`).
    pub fn with_roles(
        plan: Plan,
        loaded: Loaded,
        line: ([f32; 2], u16, f32),
        roles: &[i8],
        voiced: [bool; 8],
    ) -> Intro {
        let header = loaded.bundle.header;
        // A race-end scene (context 1) is not the race's intro: no
        // countdown of its own (`0x437910`'s tag 0 is the context's 0); the
        // others as they were.
        let timing = activate(&header, header.context != 1, true, None);
        // The anchor's flags by the context (`0x43B000`): the intros', the
        // dyno's and CareerNis1's `(1, 0, 0)`, an ending's `(0, 0, 0)`.
        let (p4, p5, _) = crate::nis_cars::scene_flags(header.context, true);
        let anchor_for_actors = Anchor::flagged(line.0, line.1, line.2, p4, p5);
        let actors = loaded.actors.map(|actors| {
            let entities = actors
                .records
                .iter()
                .map(|record| crate::nis_cars::product(&record.matrix, &anchor_for_actors.scene))
                .collect();
            let grounds = vec![None; actors.records.len()];
            let shadows = vec![None; actors.records.len()];
            let solids = loaded.solids;
            let record_solid = actors
                .records
                .iter()
                .map(|record| solids.iter().position(|s| s.hash == record.solid_hash))
                .collect();
            let spheres = solids.iter().map(nis_actor_mesh::bounding_sphere).collect();
            let spans = solids
                .iter()
                .map(|solid| {
                    solid
                        .runs
                        .iter()
                        .map(|run| nis_actor_mesh::run_span(solid, run))
                        .collect()
                })
                .collect();
            let count = actors.records.len();
            ActorPlay {
                actors,
                global: loaded.global_skeletons,
                solids,
                entities,
                grounds,
                shadows,
                record_solid,
                spheres,
                spans,
                hierarchy: vec![Vec::new(); count],
                skin: vec![Vec::new(); count],
            }
        });
        let mut scene = Scene::new(timing);
        scene.start();
        let empty = Slot {
            previous_xy: [0.0; 2],
            count: 0,
            car: -1,
        };
        let slots = by_role(&[empty; SLOTS], roles);
        let controllers: [Option<Controller>; SLOTS] = std::array::from_fn(|slot| {
            if slots[slot].car < 0 {
                return None;
            }
            let t = node_track(&loaded.bundle, &format!("ZPM_Car{}_t", slot + 1));
            let q = node_track(&loaded.bundle, &format!("ZPM_Car{}_q", slot + 1));
            Controller::new(t, q)
        });
        // The dispatcher's slot table (`0x827BA8`): scene car n is the
        // race's car in slot n - 1, every one scripted with its sound; one
        // player's view.
        let mut env = Env::standard();
        env.mapping = std::array::from_fn(|slot| slots[slot].car);
        for (slot, vehicle) in env.vehicles.iter_mut().enumerate() {
            vehicle.present = slots[slot].car >= 0;
            vehicle.sound = vehicle.present;
        }
        env.players = [true, false];
        let actions = Actions::new(
            std::array::from_fn(|slot| usize::try_from(slots[slot].car).ok()),
            voiced,
        );
        Intro {
            plan,
            scene,
            camera: loaded.camera,
            anchor: anchor_for_actors,
            slots,
            controllers,
            events: nis_events::Track::new(loaded.events),
            env,
            actions,
            replayed: None,
            tally: Tally::default(),
            countdown_interval: timing.race_c,
            last: [None; SLOTS],
            player: IDENTITY,
            bytes: loaded.bytes,
            actors,
            actor_note: loaded.actor_note,
        }
    }

    /// The actors' frame: each bound controller's clock ticked and its
    /// pose evaluated (`0x436050`); the first frame with a hit places the
    /// actor on the ground found under its bone 1 (`0x437EA7`: the local
    /// height raised by the ground's less the entity origin's world height,
    /// plus 0.05).
    fn step_actors(&mut self, dt: f32, ground: &dyn Fn([f32; 3]) -> Option<f32>) {
        let Some(play) = self.actors.as_mut() else {
            return;
        };
        for index in 0..play.actors.records.len() {
            {
                let Some(controller) = play.actors.controllers[index].as_mut() else {
                    play.hierarchy[index].clear();
                    play.skin[index].clear();
                    continue;
                };
                controller.clock.tick(dt);
                controller.evaluate_pose();
            }
            // The frame's matrices, once for the shadow, the ground and the
            // draw (each made them afresh before).
            match (
                play.actors.skeleton_of(index, &play.global),
                play.actors.controllers[index].as_ref(),
            ) {
                (Some(skeleton), Some(controller)) => nis_actors::skin_matrices_into(
                    skeleton,
                    &controller.pose,
                    &mut play.hierarchy[index],
                    &mut play.skin[index],
                ),
                _ => {
                    play.hierarchy[index].clear();
                    play.skin[index].clear();
                }
            }
            // The shadow (`0x433220`): the category's two bones through the
            // entity, the four corners' ground queried at bone B's height.
            play.shadows[index] =
                play.actors
                    .skeleton_of(index, &play.global)
                    .and_then(|skeleton| {
                        let category = shadow_category(skeleton.bones.len())?;
                        let [bone_a, bone_b] = SHADOW_BONES[category];
                        let hierarchy = &play.hierarchy[index];
                        if hierarchy.len() <= bone_b.max(bone_a) {
                            return None;
                        }
                        let entity = play.entities[index];
                        let world = |bone: usize| {
                            crate::nis_cars::point(
                                &entity,
                                [
                                    hierarchy[bone][12],
                                    hierarchy[bone][13],
                                    hierarchy[bone][14],
                                ],
                            )
                        };
                        let (a, b) = (world(bone_a), world(bone_b));
                        let (_, queries, _) = shadow_quad(a, b, [b[2]; 4]);
                        let heights: [f32; 4] = std::array::from_fn(|i| {
                            ground([queries[i][0], queries[i][1], queries[i][2] + 1.0])
                                .unwrap_or(b[2])
                        });
                        Some(shadow_quad(a, b, heights).2)
                    });
            // The ground under bone 1 on every update (`0x436165..0x436216`,
            // `+0x18` being always 1): the first hit taken, then half way to
            // each new one (`0x785C30`), the entity's origin 0.05 over it
            // (`0x785C20`). Bone 1's place, through the entity, is where the
            // ground is asked (`0x431280(1)`); what stands on it is the
            // entity's own origin, its world z (`+0x48`), so the feet do (run
            // 0244's mark: "halfway down the ground").
            if play.actors.skeleton_of(index, &play.global).is_none() {
                continue;
            }
            let hierarchy = &play.hierarchy[index];
            if hierarchy.len() < 2 {
                continue;
            }
            let bone = [hierarchy[1][12], hierarchy[1][13], hierarchy[1][14]];
            let world = crate::nis_cars::point(&play.entities[index], bone);
            let hit = ground([world[0], world[1], world[2] + 1.0]);
            play.grounds[index] = ground_step(play.grounds[index], hit);
            if let (Some(height), Some(_)) = (play.grounds[index], hit) {
                play.entities[index][14] = height + GROUND_OFFSET;
            }
        }
    }

    /// The flag girls' burning hands this frame (`0x4335C0`, run on every
    /// update while the actor has a FLARES row, whether the crowd draws or
    /// not).
    pub fn hand_flares(&self) -> Vec<HandFlare> {
        let Some(play) = self.actors.as_ref() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (index, record) in play.actors.records.iter().enumerate() {
            let Some(skeleton) = play.actors.skeleton_of(index, &play.global) else {
                continue;
            };
            let Some(row) = flare_row(record.solid_hash, skeleton.bones.len()) else {
                continue;
            };
            let skin = &play.skin[index];
            let points = FLARE_ROWS[row].1;
            for (hand, bone) in FLARE_BONES.into_iter().enumerate() {
                if let Some(matrix) = skin.get(bone) {
                    out.push(hand_points(
                        matrix,
                        &play.entities[index],
                        points[hand * 2],
                        points[hand * 2 + 1],
                    ));
                }
            }
        }
        out
    }

    /// Every bound actor's draw this frame into `out`: the solid's ranges
    /// skinned by the frame's skin matrices (`0x5BDCD0`'s palette, the
    /// worldbone program's position) in the actor's space, with the
    /// entity. The view gate first (`0x61D150`): an actor is drawn only
    /// where `sees` takes its sphere, the bind pose's grown by
    /// [`CULL_SLACK`] and [`CULL_MARGIN`] and placed by its bone 1 and its
    /// entity (ours: a sphere about the original's box test of the solid's
    /// bounds under that matrix, `0x48F6F0`, so it leaves out nothing the
    /// original draws). `crowd` is `g_CrowdEnable` (`0x870CD0`): off, no
    /// skinned actor is drawn (`0x61D1C1`).
    pub fn actor_draws_into(
        &self,
        crowd: bool,
        sees: &dyn Fn([f32; 3], f32) -> bool,
        out: &mut ActorDraws,
    ) {
        out.clear();
        let Some(play) = self.actors.as_ref() else {
            return;
        };
        let ActorDraws {
            draws,
            runs,
            vertices,
            scratch,
            culled,
        } = out;
        for index in 0..play.actors.records.len() {
            let skin = &play.skin[index];
            if skin.is_empty() {
                continue;
            }
            let Some(solid_index) = play.record_solid[index] else {
                continue;
            };
            if !crowd {
                *culled += 1;
                continue;
            }
            let solid = &play.solids[solid_index];
            let entity = play.entities[index];
            if let Some((centre, radius)) = play.spheres[solid_index] {
                let bone = skin.get(CULL_BONE).or(skin.first());
                let placed = bone.map_or(centre, |bone| crate::nis_cars::point(bone, centre));
                let world = crate::nis_cars::point(&entity, placed);
                if !sees(world, radius * CULL_SLACK + CULL_MARGIN) {
                    *culled += 1;
                    continue;
                }
            }
            let first_run = runs.len();
            for (run, span) in solid.runs.iter().zip(&play.spans[solid_index]) {
                let Some(span) = *span else {
                    continue;
                };
                let palette = nis_actor_mesh::palette_matrices(run, skin);
                let start = vertices.len();
                nis_actor_mesh::skin_run_into(solid, run, span, &palette, scratch, vertices);
                let hash = solid
                    .texture_hashes
                    .get(usize::from(run.texture_index))
                    .copied()
                    .unwrap_or(0);
                runs.push((hash, start..vertices.len()));
            }
            draws.push(ActorDraw {
                entity,
                runs: first_run..runs.len(),
            });
        }
    }

    /// The cars that follow a track in this scene (the race's others stay
    /// on the grid).
    pub fn tracked(&self) -> Vec<usize> {
        (0..SLOTS)
            .filter(|&slot| self.controllers[slot].is_some())
            .map(|slot| self.slots[slot].car as usize)
            .collect()
    }

    fn pose_of(&mut self, slot: usize) -> Option<CarTarget> {
        let controller = self.controllers[slot].as_mut()?;
        let count = self.slots[slot].count;
        let bone = controller.bone();
        let placed = place(&bone, &self.anchor.rotation, &self.anchor.translation, 0.0);
        self.last[slot] = Some(placed);
        self.slots[slot].previous_xy = [placed.position[0], placed.position[1]];
        self.slots[slot].count = self.slots[slot].count.wrapping_add(1);
        if self.slots[slot].car == 0 {
            let (s, c) = (f32::from(placed.yaw) / 65_536.0 * std::f32::consts::TAU).sin_cos();
            let mut orientation = IDENTITY;
            orientation[0] = c;
            orientation[1] = s;
            orientation[4] = -s;
            orientation[5] = c;
            self.player = car_matrix(&orientation, [placed.position[0], placed.position[1], 0.0]);
        }
        Some(CarTarget {
            pose: CarPose {
                car: self.slots[slot].car as usize,
                xy: [placed.position[0], placed.position[1]],
                yaw: placed.yaw,
            },
            count,
        })
    }

    /// One frame of `dt` seconds: the clock, the cars, the camera, the
    /// events. `ground` is the world's height under a point (the camera's
    /// scene-space ends follow it).
    pub fn step(&mut self, dt: f32, ground: &dyn Fn([f32; 3]) -> Option<f32>) -> Step {
        let tick = self.scene.tick(dt);
        self.step_actors(dt, ground);
        let mut targets = Vec::new();
        if tick.car == CarMode::Update {
            for slot in 0..SLOTS {
                if let Some(controller) = self.controllers[slot].as_mut() {
                    controller.clock.tick(dt);
                }
                targets.extend(self.pose_of(slot));
            }
        }
        let poses = targets.iter().map(|target| target.pose).collect();
        let ticked = self.events.tick(dt, &self.env);
        self.count(&ticked);
        let mut actions = self.replayed.take().unwrap_or_default();
        actions.merge(self.actions.apply(&ticked, dt));
        Step {
            camera: self.camera(ground),
            poses,
            targets,
            tick,
            released: tick.hud_released,
            actions,
        }
    }

    /// A frame past the release (`0x43ABC0` on to the end): the clock and
    /// the events only, the cars and the camera the race's.
    pub fn tail(&mut self, dt: f32) -> (Tick, nis_actions::Frame) {
        let tick = self.scene.tick(dt);
        self.step_actors(dt, &|_| None);
        let ticked = self.events.tick(dt, &self.env);
        self.count(&ticked);
        (tick, self.actions.apply(&ticked, dt))
    }

    /// The input skips the camera phase (`0x43B460`): the clock to the
    /// start, every car's frame from 0 by the whole time, the events
    /// replayed. The cars' poses are returned for the race to put them on,
    /// each with the count 0 the seek leaves (a teleport).
    pub fn skip(&mut self) -> Vec<CarTarget> {
        let Some(seconds) = self.scene.skip(false) else {
            return Vec::new();
        };
        let mut poses = Vec::new();
        for slot in 0..SLOTS {
            if let Some(controller) = self.controllers[slot].as_mut() {
                controller.rewind();
                controller.clock.tick(seconds);
            }
            self.slots[slot].count = 0;
            poses.extend(self.pose_of(slot));
        }
        // The seek replays the records before it through the dispatcher;
        // the persistent triples stay (`0x43AF80`).
        let ticked = self.events.seek(seconds, &self.env);
        self.count(&ticked);
        self.replayed = Some(self.actions.apply(&ticked, 0.0));
        poses
    }

    fn count(&mut self, ticked: &nis_events::Ticked) {
        self.tally.records += ticked.due.len();
        self.tally.actions += ticked.actions.len();
        self.tally.reissued += ticked.reissued.len();
    }

    /// The camera at the clock: `None` past the start, or without a track.
    pub fn camera(&self, ground: &dyn Fn([f32; 3]) -> Option<f32>) -> Option<View> {
        let track = self.camera.as_ref()?;
        evaluate(
            track,
            self.scene.camera_time(),
            &Inputs {
                car: self.player,
                scene: self.anchor.scene,
                clock: (self.scene.elapsed * 4001.0) as i32,
                mirror: false,
                ground,
            },
        )
    }

    /// The scene's descriptive line for the log.
    pub fn describe(&self) -> String {
        // The scene's name off its bundle (`NIS/Scene_<name>_BundleB.bun`).
        let name = self
            .plan
            .bundle
            .rsplit('/')
            .next()
            .and_then(|file| file.strip_prefix("Scene_"))
            .and_then(|file| file.strip_suffix("_BundleB.bun"))
            .map_or_else(|| format!("IntroNis{:02}", self.plan.scene), str::to_string);
        format!(
            "{name} camera {} (row {} of {:?}) start {:.2} s end {:.2} s countdown {:.3} s a count, tracks for cars {:?}, {} events, {}",
            self.plan.camera,
            self.plan.row,
            self.plan.candidates,
            self.scene.timing.start,
            self.scene.timing.end,
            self.countdown_interval.unwrap_or(0.0),
            self.tracked(),
            self.events.records.len(),
            if self.camera.is_some() {
                "camera track found"
            } else {
                "no camera track"
            }
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Item 157: an actor's ground on every update, smoothed by half
    /// (`0x436165..0x436216`); the blot's rows by the bones.
    /// Item 157: the flag girl's hand A of MODEL_9 at the identity
    /// (`tools/research-effects-left/REPORT.md` 2b's vectors).
    #[test]
    fn a_flag_girls_hand_burns_where_the_table_says() {
        let identity: Matrix = [
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ];
        let [a, a2, _, _] = FLARE_ROWS[3].1;
        let hand = hand_points(&identity, &identity, a, a2);
        let near = |x: [f32; 3], y: [f32; 3]| (0..3).all(|i| (x[i] - y[i]).abs() < 1e-4);
        assert!(
            near(hand.corona(), [0.65671, -0.14523, 1.01393]),
            "{hand:?}"
        );
        assert!(
            near(hand.carried(), [0.99707, -1.62948, -0.59216]),
            "{:?}",
            hand.carried()
        );
        let names: Vec<u32> = FLARE_ROWS
            .iter()
            .map(|(name, _)| crate::car_parts_db::bstring_hash(name))
            .collect();
        assert!(names.contains(&0x696B_B80A) && names.contains(&0x7D29_E329));
        assert_eq!(flare_row(0x696B_B80A, 35), Some(3));
        assert_eq!(flare_row(0x696B_B80A, 24), None);
    }

    #[test]
    fn an_actor_stands_on_its_smoothed_ground() {
        let mut ground = None;
        let mut heights = Vec::new();
        for hit in [1.0, 1.0, 2.0, 2.0] {
            ground = ground_step(ground, Some(hit));
            heights.push(ground.unwrap() + GROUND_OFFSET);
        }
        assert_eq!(heights, [1.05, 1.05, 1.55, 1.8]);
        assert_eq!(ground_step(Some(3.0), None), Some(3.0));
        assert_eq!(shadow_category(35), Some(0));
        assert_eq!(shadow_category(24), Some(1));
        assert_eq!(shadow_category(30), None);
    }
    use crate::nis_bundle::game_file;
    use crate::test_track::{parse_markers, Track as GridTrack};

    #[test]
    fn a_circuit_race_plays_its_scene_to_the_grid() {
        let (Some(common), Some(root)) = (
            game_file(COMMON_FILE),
            game_file("TRACKS/ROUTESL4RA/TrackPosMarkersAll.bin"),
        ) else {
            return;
        };
        let game = root.rsplit_once("/TRACKS").unwrap().0.to_string();
        let tables = Tables::read(&common).unwrap();
        let markers = parse_markers(&std::fs::read(&root).unwrap());
        // Four cars on a circuit (class 1), forward: IntroNis08.
        let cars: Vec<RaceCar> = (0..4)
            .map(|i| RaceCar {
                kind: if i == 0 { 1 } else { 2 },
                role: i as i8 + 1,
                remote: false,
            })
            .collect();
        // The normal selector (`0x436840` case 0): track 4001's forward
        // filter lets rows 6, 13, 15, 16, 20, 22, 24 and 41 by, and a
        // player of role 1 among four cars on a circuit takes 6 (IntroNis03,
        // camera 2), 15 and 16 (IntroNis08, cameras 2 and 3). Seed 1 is 15.
        let request = RaceRequest {
            cars,
            track: 4001,
            track_class: 1,
            backward: false,
            seed: 1,
            crowd: true,
            suv: false,
            hydraulics: 0,
        };
        let plan = plan(&tables, &request).expect("a circuit of four has a scene");
        assert_eq!(plan.candidates, vec![6, 15, 16]);
        assert_eq!((plan.scene, plan.row, plan.camera), (8, 15, 2));
        let loaded = load(&game, &plan).expect("the scene loads");
        assert!(loaded.camera.is_some(), "the camera track is found");
        // The two actors' solids read since their payload keeps the file's
        // alignment (`nis_actor_mesh::solids_placed`): 412,813 bytes.
        assert!(loaded.bytes < 500_000, "{} bytes read", loaded.bytes);
        let (position, angle) = start_line(&markers, 4001, false).unwrap();
        let mut intro = Intro::new(
            plan,
            loaded,
            ([position[0], position[1]], angle, position[2]),
            4,
            nis_actions::PLAYER_VOICE,
        );
        assert_eq!(intro.tracked(), vec![0, 1, 2, 3]);
        let grid = GridTrack::from_markers(&markers, 4001).unwrap();
        let mut last = std::collections::HashMap::new();
        let mut first_camera = None;
        let mut camera_frames = 0;
        let mut released = None;
        let ground = |_: [f32; 3]| None;
        for frame in 0..1_000 {
            let step = intro.step(1.0 / 30.0, &ground);
            for pose in &step.poses {
                last.insert(pose.car, *pose);
            }
            if let Some(view) = step.camera {
                camera_frames += 1;
                first_camera.get_or_insert(view);
                // The camera sees the grid: within 60 m of the line.
                let near = (view.eye[0] - position[0]).hypot(view.eye[1] - position[1]);
                assert!(
                    near < 60.0,
                    "frame {frame}: the eye is {near} m from the line"
                );
                assert!(view.fov_degrees() > 10.0 && view.fov_degrees() < 120.0);
            }
            if step.released && released.is_none() {
                released = Some(frame);
            }
        }
        // Six seconds of 30 frames: the camera runs to the start.
        assert!(
            (178..=182).contains(&camera_frames),
            "{camera_frames} camera frames"
        );
        assert!(
            released.is_some_and(|f| (178..=182).contains(&f)),
            "{released:?}"
        );
        // Each car ends within 0.4 m of its grid slot (track 4001's slots are
        // the standard ones the scene was authored on).
        for (car, pose) in &last {
            let (slot, _) = grid.grid[*car];
            let off = (pose.xy[0] - slot[0]).hypot(pose.xy[1] - slot[1]);
            assert!(off < 0.4, "car {car} ends {off} m from its slot");
            let heading = pose.heading() - grid.grid[*car].1;
            let wrapped = heading.sin().atan2(heading.cos()).abs();
            assert!(
                wrapped < 0.1,
                "car {car} ends {wrapped} rad off its heading"
            );
        }
        assert_eq!(last.len(), 4);
        // The camera ended; events ticked.
        assert!(intro.tally.records > 0);
        assert!((intro.countdown_interval.unwrap() - 0.8889).abs() < 1.0e-3);
    }

    /// N68's view gate (`0x61D150`) and Crowd (`0x870CD0`): every posed
    /// actor drawn where the view takes it, none with Crowd off or out of
    /// the view, each run's triangles whole; the buffers kept between
    /// frames.
    #[test]
    fn the_view_gate_and_the_crowd_choose_the_actors() {
        let (Some(common), Some(root_a), Some(root_f)) = (
            game_file(COMMON_FILE),
            game_file("TRACKS/ROUTESL4RA/TrackPosMarkersAll.bin"),
            game_file("TRACKS/ROUTESL4RF/TrackPosMarkersAll.bin"),
        ) else {
            return;
        };
        let game = root_a.rsplit_once("/TRACKS").unwrap().0.to_string();
        let tables = Tables::read(&common).unwrap();
        let markers_a = parse_markers(&std::fs::read(&root_a).unwrap());
        let markers_f = parse_markers(&std::fs::read(&root_f).unwrap());
        let mut drawn = 0;
        let mut out = ActorDraws::default();
        for (scene, cars, track) in [
            (8, 4, 4001),
            (12, 4, 4601),
            (13, 4, 4601),
            (14, 2, 4001),
            (20, 6, 4001),
            (21, 2, 4001),
        ] {
            let markers = if track == 4601 {
                &markers_f
            } else {
                &markers_a
            };
            let (position, angle) = start_line(markers, track, false).unwrap();
            let hash = tables
                .scenes
                .iter()
                .map(|s| s.hash)
                .find(|&h| tables.scene_number(h) == Some(scene))
                .unwrap();
            let bundle = tables.files(hash).unwrap()[0].replace('\\', "/");
            let plan = Plan {
                hash,
                scene,
                camera: 0,
                row: 0,
                candidates: vec![0],
                sidecar: bundle.replace("_BundleB.bun", "_EvtTrk.txt"),
                bundle: bundle.clone(),
                camera_for: Some(0),
                roles: None,
            };
            let loaded = load(&game, &plan).unwrap();
            let mut intro = Intro::new(
                plan,
                loaded,
                ([position[0], position[1]], angle, position[2]),
                cars,
                nis_actions::PLAYER_VOICE,
            );
            let ground = |_: [f32; 3]| None;
            for _ in 0..10 {
                intro.step(1.0 / 30.0, &ground);
            }
            let Some(play) = intro.actors.as_ref() else {
                continue;
            };
            let posed = (0..play.skin.len())
                .filter(|&i| !play.skin[i].is_empty() && play.record_solid[i].is_some())
                .count();
            intro.actor_draws_into(true, &|_, _| true, &mut out);
            assert_eq!((out.draws.len(), out.culled), (posed, 0), "scene {scene}");
            let wanted: usize = (0..play.skin.len())
                .filter(|&i| !play.skin[i].is_empty())
                .filter_map(|i| play.record_solid[i])
                .map(|solid| {
                    play.solids[solid]
                        .runs
                        .iter()
                        .map(|r| r.index_count)
                        .sum::<usize>()
                })
                .sum();
            assert_eq!(out.vertices.len(), wanted, "scene {scene}: every run whole");
            let capacity = out.vertices.capacity();
            intro.actor_draws_into(true, &|_, _| true, &mut out);
            assert_eq!(out.vertices.capacity(), capacity, "the buffers are kept");
            intro.actor_draws_into(false, &|_, _| true, &mut out);
            assert_eq!((out.draws.len(), out.culled), (0, posed), "scene {scene}");
            intro.actor_draws_into(true, &|_, _| false, &mut out);
            assert_eq!((out.draws.len(), out.culled), (0, posed), "scene {scene}");
            assert!(out.vertices.is_empty());
            drawn += posed;
        }
        assert!(drawn > 0, "some scene's actors are drawn");
    }

    #[test]
    fn a_skip_puts_the_cars_on_their_slots_at_once() {
        let (Some(common), Some(root)) = (
            game_file(COMMON_FILE),
            game_file("TRACKS/ROUTESL4RA/TrackPosMarkersAll.bin"),
        ) else {
            return;
        };
        let game = root.rsplit_once("/TRACKS").unwrap().0.to_string();
        let tables = Tables::read(&common).unwrap();
        let markers = parse_markers(&std::fs::read(&root).unwrap());
        // Four cars, seed 1: row 15, IntroNis08's camera 2, whose cars end
        // on track 4001's slots.
        let cars: Vec<RaceCar> = (0..4)
            .map(|i| RaceCar {
                kind: if i == 0 { 1 } else { 2 },
                role: i as i8 + 1,
                remote: false,
            })
            .collect();
        let plan = plan(
            &tables,
            &RaceRequest {
                cars,
                track: 4001,
                track_class: 1,
                backward: false,
                seed: 1,
                crowd: true,
                suv: false,
                hydraulics: 0,
            },
        )
        .unwrap();
        let loaded = load(&game, &plan).unwrap();
        let (position, angle) = start_line(&markers, 4001, false).unwrap();
        let mut intro = Intro::new(
            plan,
            loaded,
            ([position[0], position[1]], angle, position[2]),
            4,
            nis_actions::PLAYER_VOICE,
        );
        let ground = |_: [f32; 3]| None;
        intro.step(1.0 / 30.0, &ground);
        let targets = intro.skip();
        assert_eq!(targets.len(), 4);
        let grid = GridTrack::from_markers(&markers, 4001).unwrap();
        for CarTarget { pose, count } in targets {
            // The seek leaves every controller at 0: a teleport.
            assert_eq!(count, 0);
            let (slot, _) = grid.grid[pose.car];
            assert!((pose.xy[0] - slot[0]).hypot(pose.xy[1] - slot[1]) < 0.4);
        }
        // The next frame releases the HUD and the camera is gone.
        let step = intro.step(1.0 / 30.0, &ground);
        assert!(step.released);
        assert!(step.camera.is_none());
        assert!(step.poses.is_empty());
    }

    #[test]
    fn each_car_ends_on_the_slot_of_its_role() {
        let (Some(common), Some(root)) = (
            game_file(COMMON_FILE),
            game_file("TRACKS/ROUTESL4RA/TrackPosMarkersAll.bin"),
        ) else {
            return;
        };
        let game = root.rsplit_once("/TRACKS").unwrap().0.to_string();
        let tables = Tables::read(&common).unwrap();
        let markers = parse_markers(&std::fs::read(&root).unwrap());
        // The player drawn onto the third slot (`race_grid`, order 3):
        // scene car 3 is the player, the opponent drawn takes car 1's.
        let roles: [i8; 4] = [3, 2, 1, 4];
        let cars: Vec<RaceCar> = roles
            .iter()
            .enumerate()
            .map(|(i, &role)| RaceCar {
                kind: if i == 0 { 1 } else { 2 },
                role,
                remote: false,
            })
            .collect();
        let request = RaceRequest {
            cars,
            track: 4001,
            track_class: 1,
            backward: false,
            seed: 1,
            crowd: true,
            suv: false,
            hydraulics: 0,
        };
        let plan = plan(&tables, &request).expect("a scene for the player on slot 3");
        let loaded = load(&game, &plan).unwrap();
        let (position, angle) = start_line(&markers, 4001, false).unwrap();
        let mut intro = Intro::with_roles(
            plan,
            loaded,
            ([position[0], position[1]], angle, position[2]),
            &roles,
            nis_actions::PLAYER_VOICE,
        );
        let ground = |_: [f32; 3]| None;
        intro.step(1.0 / 30.0, &ground);
        let targets = intro.skip();
        assert_eq!(targets.len(), 4);
        let grid = GridTrack::from_markers(&markers, 4001).unwrap();
        for CarTarget { pose, .. } in targets {
            let (slot, _) = grid.grid[roles[pose.car] as usize - 1];
            assert!(
                (pose.xy[0] - slot[0]).hypot(pose.xy[1] - slot[1]) < 1.5,
                "car {} off its slot",
                pose.car
            );
        }
    }

    #[test]
    fn every_race_scene_plays_through_on_every_camera() {
        let (Some(common), Some(root_a), Some(root_f)) = (
            game_file(COMMON_FILE),
            game_file("TRACKS/ROUTESL4RA/TrackPosMarkersAll.bin"),
            game_file("TRACKS/ROUTESL4RF/TrackPosMarkersAll.bin"),
        ) else {
            return;
        };
        let game = root_a.rsplit_once("/TRACKS").unwrap().0.to_string();
        let tables = Tables::read(&common).unwrap();
        let markers_a = parse_markers(&std::fs::read(&root_a).unwrap());
        let markers_f = parse_markers(&std::fs::read(&root_f).unwrap());
        // The six race scenes, with the car counts their rows allow, a track
        // of the class they are for (the circuit 4001, Street X 4601) and
        // how far a car may end from its grid slot there: the sprint scenes
        // were authored for the two-wide grid, and 12 and 13 leave a car a
        // metre off its slot.
        let mut cameras = 0;
        for (scene, cars, track, slots) in [
            (8, 4, 4001, Some(0.4)),
            (12, 4, 4601, Some(1.5)),
            (13, 4, 4601, Some(1.0)),
            (14, 2, 4001, None),
            (20, 6, 4001, None),
            (21, 2, 4001, None),
        ] {
            let markers = if track == 4601 {
                &markers_f
            } else {
                &markers_a
            };
            let (position, angle) = start_line(markers, track, false).unwrap();
            let grid = GridTrack::from_markers(markers, track).unwrap();
            let hash = tables
                .scenes
                .iter()
                .map(|s| s.hash)
                .find(|&h| tables.scene_number(h) == Some(scene))
                .unwrap();
            let bundle = tables.files(hash).unwrap()[0].replace('\\', "/");
            for camera in 0..8 {
                let plan = Plan {
                    hash,
                    scene,
                    camera,
                    row: 0,
                    candidates: vec![0],
                    sidecar: bundle.replace("_BundleB.bun", "_EvtTrk.txt"),
                    bundle: bundle.clone(),
                    camera_for: Some(0),
                    roles: None,
                };
                let loaded = load(&game, &plan).unwrap();
                if loaded.camera.is_none() {
                    continue;
                }
                cameras += 1;
                let mut intro = Intro::new(
                    plan,
                    loaded,
                    ([position[0], position[1]], angle, position[2]),
                    cars,
                    nis_actions::PLAYER_VOICE,
                );
                let start = intro.scene.timing.start;
                let ground = |_: [f32; 3]| None;
                let mut last = std::collections::HashMap::new();
                let mut frames = 0;
                for _ in 0..1_000 {
                    let step = intro.step(1.0 / 30.0, &ground);
                    for pose in &step.poses {
                        last.insert(pose.car, *pose);
                    }
                    if let Some(view) = step.camera {
                        frames += 1;
                        let near = (view.eye[0] - position[0]).hypot(view.eye[1] - position[1]);
                        assert!(
                            near < 80.0,
                            "scene {scene} camera {camera}: eye {near} m out"
                        );
                        assert!(
                            view.fov_degrees() > 8.0 && view.fov_degrees() < 120.0,
                            "scene {scene} camera {camera}: fov {}",
                            view.fov_degrees()
                        );
                        assert!(view.letterbox <= 0.13, "letterbox {}", view.letterbox);
                        assert!(view.eye.iter().all(|v| v.is_finite()));
                        assert!(view.look.iter().all(|v| v.is_finite()));
                    }
                    if step.released {
                        break;
                    }
                }
                let seconds = start * 30.0;
                assert!(
                    (frames as f32 - seconds).abs() < 3.0,
                    "scene {scene} camera {camera}: {frames} camera frames for {seconds}"
                );
                for (car, pose) in &last {
                    let (slot, _) = grid.grid[*car];
                    let off = (pose.xy[0] - slot[0]).hypot(pose.xy[1] - slot[1]);
                    if let Some(most) = slots {
                        assert!(
                            off < most,
                            "scene {scene} car {car} ends {off} m from its slot"
                        );
                    }
                }
            }
        }
        assert!(cameras >= 20, "{cameras} cameras played");
    }

    /// Every row of the normal selector, the scenes an offline race may
    /// get (IntroNis01 to 27 on their rows' cameras): its bundle and its
    /// camera track found, played to the frame it hands the race back,
    /// every view finite and near the line.
    #[test]
    fn every_offline_row_loads_and_plays() {
        let (Some(common), Some(root_a), Some(root_f)) = (
            game_file(COMMON_FILE),
            game_file("TRACKS/ROUTESL4RA/TrackPosMarkersAll.bin"),
            game_file("TRACKS/ROUTESL4RF/TrackPosMarkersAll.bin"),
        ) else {
            return;
        };
        let game = root_a.rsplit_once("/TRACKS").unwrap().0.to_string();
        let tables = Tables::read(&common).unwrap();
        let markers_a = parse_markers(&std::fs::read(&root_a).unwrap());
        let markers_f = parse_markers(&std::fs::read(&root_f).unwrap());
        let mut lines = Vec::new();
        for row in &tables.normal {
            // A sprint's scene on Street X's line, the rest on the circuit's.
            let (markers, track) = if row.track_class == 2 {
                (&markers_f, 4601)
            } else {
                (&markers_a, 4001)
            };
            let (position, angle) = start_line(markers, track, false).unwrap();
            let scene = tables.scene_number(row.hash).expect("the row's scene");
            let bundle = tables
                .files(row.hash)
                .unwrap()
                .iter()
                .find(|file| file.contains("BundleB"))
                .unwrap()
                .replace('\\', "/");
            let plan = Plan {
                hash: row.hash,
                scene,
                camera: u32::from(row.camera),
                row: row.index,
                candidates: vec![row.index],
                sidecar: bundle.replace("_BundleB.bun", "_EvtTrk.txt"),
                bundle,
                camera_for: None,
                roles: None,
            };
            let loaded = load(&game, &plan).unwrap();
            assert!(
                loaded.camera.is_some(),
                "row {}: IntroNis{scene:02} has no camera {}",
                row.index,
                row.camera
            );
            let cars = usize::from(row.max_cars);
            let mut intro = Intro::new(
                plan,
                loaded,
                ([position[0], position[1]], angle, position[2]),
                cars,
                nis_actions::PLAYER_VOICE,
            );
            let ground = |_: [f32; 3]| None;
            let grid = GridTrack::from_markers(markers, track).unwrap();
            let mut last = std::collections::HashMap::new();
            let mut frames = 0;
            let mut released = false;
            for _ in 0..1_000 {
                let step = intro.step(1.0 / 30.0, &ground);
                for pose in &step.poses {
                    last.insert(pose.car, *pose);
                }
                if let Some(view) = step.camera {
                    frames += 1;
                    let near = (view.eye[0] - position[0]).hypot(view.eye[1] - position[1]);
                    assert!(near < 120.0, "row {}: eye {near} m out", row.index);
                    assert!(view.eye.iter().chain(&view.look).all(|v| v.is_finite()));
                }
                if step.released {
                    released = true;
                    break;
                }
            }
            assert!(
                released,
                "row {}: IntroNis{scene:02} never hands back",
                row.index
            );
            // How far its cars end from track's slots (reported: a scene
            // is authored for its own grid).
            let off = last
                .iter()
                .map(|(car, pose)| {
                    let (slot, _) = grid.grid[*car];
                    (pose.xy[0] - slot[0]).hypot(pose.xy[1] - slot[1])
                })
                .fold(0.0f32, f32::max);
            lines.push(format!(
                "row {:2}: IntroNis{scene:02} camera {} for {cars} cars on {track}, {frames} camera frames, cars end within {off:.2} m of the slots",
                row.index, row.camera
            ));
        }
        eprintln!("{}", lines.join("\n"));
        assert_eq!(lines.len(), 42);
    }

    /// The normal selector (`0x436840` case 0), an offline race's, for a
    /// player of role 1 (the port's grid puts the player on slot 1) and the
    /// computer's cars. The rows are `InGameCommon.bun`'s; the expectations
    /// were worked out from the table apart from this code.
    #[test]
    fn the_races_the_original_has_a_scene_for_are_these() {
        let Some(common) = game_file(COMMON_FILE) else {
            return;
        };
        let tables = Tables::read(&common).unwrap();
        assert_eq!(tables.normal.len(), 42);
        // The tracks' classes (`+0xF6`) as GLOBALB.BUN keeps them.
        if let Some(globalb) = game_file("GLOBAL/GLOBALB.BUN") {
            let globalb = std::fs::read(globalb).unwrap();
            for (track, class) in [(4001, 1), (4301, 2), (4701, 3), (4708, 6)] {
                assert_eq!(track_class(&globalb, track), Some(class), "{track}");
            }
        }
        let ask = |track: i32, class: i32, count: usize, crowd: bool, suv: bool| {
            let cars: Vec<RaceCar> = (0..count)
                .map(|i| RaceCar {
                    kind: if i == 0 { 1 } else { 2 },
                    role: i as i8 + 1,
                    remote: false,
                })
                .collect();
            plan(
                &tables,
                &RaceRequest {
                    cars,
                    track,
                    track_class: class,
                    backward: false,
                    seed: 0,
                    crowd,
                    suv,
                    hydraulics: 0,
                },
            )
        };
        let rows = |track: i32, class: i32, count: usize| {
            ask(track, class, count, true, false).map(|plan| plan.candidates)
        };
        // A circuit, track 4001: IntroNis03's camera 2 for two or three
        // cars, IntroNis08's cameras 2 and 3 as well for four; none past.
        assert_eq!(rows(4001, 1, 2), Ok(vec![6]));
        assert_eq!(rows(4001, 1, 3), Ok(vec![6]));
        assert_eq!(rows(4001, 1, 4), Ok(vec![6, 15, 16]));
        assert!(rows(4001, 1, 5).is_err());
        // A sprint, track 4301: IntroNis13's cameras 1 and 2.
        for count in 2..=4 {
            assert_eq!(rows(4301, 2, count), Ok(vec![23, 24]), "{count} cars");
        }
        // Class 3, track 4701: two cars IntroNis13's camera 0 or IntroNis20's
        // camera 2; three and four IntroNis20's camera 2; five and six its
        // cameras 0 and 1.
        assert_eq!(rows(4701, 3, 2), Ok(vec![22, 33]));
        assert_eq!(rows(4701, 3, 4), Ok(vec![33]));
        assert_eq!(rows(4701, 3, 6), Ok(vec![31, 32]));
        // The test tracks' class 6 has no row.
        assert!(rows(4708, 6, 2).is_err());
        // Crowd Off: no scene at all.
        assert_eq!(
            ask(4001, 1, 4, false, false),
            Err("no scene: Crowd is Off (0x5BF6D0)".to_string())
        );
        // An SUV race: IntroNis08 and 12 only.
        assert_eq!(
            ask(4001, 1, 4, true, true).map(|plan| plan.candidates),
            Ok(vec![15, 16])
        );
        assert!(ask(4301, 2, 4, true, true).is_err());
    }
}

// ---------------------------------------------------------------------------
// The director
// ---------------------------------------------------------------------------

/// Everything the load thread hands back.
pub struct Prepared {
    pub plan: Plan,
    pub loaded: Loaded,
    pub millis: f32,
}

/// The whole of the load, on the thread: the selector, the pick, the files.
/// `Err` is either a race with no scene or a failure; the words go to the
/// log.
pub fn prepare(root: &str, request: &RaceRequest) -> Result<Prepared, String> {
    let started = std::time::Instant::now();
    let tables = Tables::read(&format!("{root}/{COMMON_FILE}"))?;
    let plan = plan(&tables, request)?;
    let loaded = load(root, &plan)?;
    Ok(Prepared {
        plan,
        loaded,
        millis: started.elapsed().as_secs_f32() * 1000.0,
    })
}

/// `0x785C20`: an actor's origin over the ground found under its bone 1.
const GROUND_OFFSET: f32 = 0.05;

/// The flag girls' hand flares (`0x7EA110`, stride `0x34`, read from the
/// reference executable; item 157): each FLARES solid's name and its points
/// A and A2 for one hand, B and B2 for the other, in the hands' bones'
/// space (`0x4335C0`).
pub const FLARE_ROWS: [(&str, [[f32; 3]; 4]); 4] = [
    (
        "FLAG_GIRL_MODEL_5_FLARES",
        [
            [0.68651, -0.0878, 1.20303],
            [0.59256, 0.0478, 1.20204],
            [-0.68651, -0.0878, 1.20303],
            [-0.59256, 0.0478, 1.20204],
        ],
    ),
    (
        "FLAG_GIRL_MODEL_7_FLARES",
        [
            [0.6642, -0.22838, 1.22188],
            [0.56942, 0.05576, 1.20907],
            [-0.6642, -0.22838, 1.22188],
            [-0.56942, 0.05576, 1.20907],
        ],
    ),
    (
        "FLAG_GIRL_MODEL_8_FLARES",
        [
            [0.67353, -0.03972, 1.14111],
            [0.58962, 0.08162, 1.20232],
            [-0.67353, -0.03972, 1.14111],
            [-0.58962, 0.08162, 1.20232],
        ],
    ),
    (
        "FLAG_GIRL_MODEL_9_FLARES",
        [
            [0.61865, -0.08303, 1.03653],
            [0.5235, 0.07247, 1.09304],
            [-0.61865, -0.08303, 1.03653],
            [-0.5235, 0.07247, 1.09304],
        ],
    ),
];

/// `0x7EA1E8`: the hands' bones of a 35-bone skeleton, the only one a
/// FLARES row binds to (`0x437BE0`'s tail).
pub const FLARE_BONES: [usize; 2] = [18, 28];
/// `0x785BF4`: the corona sits this far on past the hand, along `P - P2`.
pub const FLARE_REACH: f32 = 0.4;
/// `0x785BFC`: the bursts carry `normalize(P - P2)` times this.
pub const FLARE_PUSH: f32 = 2.0;
/// The hand's point light (`0x433090`, colour `0x80A991DF` by the port's
/// byte-0-red reading, outer radius 3.7, inner 0).
pub const FLARE_COLOUR: [u8; 3] = [223, 145, 169];
pub const FLARE_RADIUS: f32 = 3.7;

/// One burning hand this frame (`0x433090(i, P, P - P2)`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HandFlare {
    /// `P`, in the world.
    pub point: [f32; 3],
    /// `P - P2`.
    pub toward: [f32; 3],
}

impl HandFlare {
    /// The kind-14 corona's place, `P + 0.4 (P - P2)`.
    pub fn corona(&self) -> [f32; 3] {
        std::array::from_fn(|axis| self.point[axis] + FLARE_REACH * self.toward[axis])
    }

    /// What the `XECH_FLAG_GIRL_FLARE` bursts carry, `normalize(P - P2) x 2`.
    pub fn carried(&self) -> [f32; 3] {
        let length = self.toward.iter().map(|v| v * v).sum::<f32>().sqrt();
        if !(length > 0.0) {
            return [0.0; 3];
        }
        self.toward.map(|v| v / length * FLARE_PUSH)
    }
}

/// The FLARES row an actor's solid binds (`+0x1C`, set to the row whose
/// name hash is the record's `+0x50`), only on a 35-bone skeleton.
pub fn flare_row(solid_hash: u32, bones: usize) -> Option<usize> {
    if bones != 35 {
        return None;
    }
    FLARE_ROWS
        .iter()
        .position(|(name, _)| crate::car_parts_db::bstring_hash(name) == solid_hash)
}

/// A hand's two world points: `point` through the bone's skin matrix and
/// the entity's world matrix (`anim+0x2C`, `entity+0x10`).
fn hand_points(skin: &Matrix, entity: &Matrix, a: [f32; 3], a2: [f32; 3]) -> HandFlare {
    let world = |p: [f32; 3]| crate::nis_cars::point(entity, crate::nis_cars::point(skin, p));
    let (p, p2) = (world(a), world(a2));
    HandFlare {
        point: p,
        toward: std::array::from_fn(|axis| p[axis] - p2[axis]),
    }
}

/// `0x436165..0x436216`'s smoothing of an actor's ground (`+0x20`): the
/// first hit as it is, each later one half way to it (`0x785C30`); a miss
/// keeps it.
fn ground_step(previous: Option<f32>, hit: Option<f32>) -> Option<f32> {
    match (previous, hit) {
        (Some(previous), Some(height)) => Some(0.5 * height + 0.5 * previous),
        (None, Some(height)) => Some(height),
        (previous, None) => previous,
    }
}

/// The blot's row by the skeleton's bones (`0x437DFB..0x437FF0`'s
/// `+0x24`): 35 bones row 0, 24 row 1, any other no blot.
fn shadow_category(bones: usize) -> Option<usize> {
    match bones {
        35 => Some(0),
        24 => Some(1),
        _ => None,
    }
}
/// `0x785C24`: a shadow corner's height over the ground.
const SHADOW_LIFT: f32 = 0.05;
/// `0x785C28`, `0x785C2C`: the shadow's width and its longitudinal
/// extension, each halved (`0x784260`).
const SHADOW_HALF_WIDTH: f32 = 0.35;
const SHADOW_HALF_LENGTH: f32 = 0.25;
/// `CHARACTERSHADOW`'s hash, the texture of the actors' shadows, in every
/// scene bundle's packs.
pub const CHARACTER_SHADOW: u32 = 0x6F82_E892;
/// `0x7EA1E0`, `0x7EA1F0`: the two bones a shadow spans, by category (35
/// bones, then 24).
const SHADOW_BONES: [[usize; 2]; 2] = [[5, 9], [5, 8]];

/// `0x433220`'s shadow quad: from bone `b` back by a quarter metre to bone
/// `a` forward by a quarter along their direction (`(1, 0)` when they
/// stand on one point), 0.35 to each side, the corners at the ground's
/// height there (`heights`, queried at `b`'s height) plus 0.05; in the
/// order front-right, front-left, back-left, back-right, with the UVs
/// (0,0), (1,0), (1,1), (0,1).
pub fn shadow_quad(
    a: [f32; 3],
    b: [f32; 3],
    heights: [f32; 4],
) -> ([f32; 2], [[f32; 3]; 4], [[f32; 3]; 4]) {
    let dx = f64::from(a[0]) - f64::from(b[0]);
    let dy = f64::from(a[1]) - f64::from(b[1]);
    let direction = if dx == 0.0 && dy == 0.0 {
        [1.0f32, 0.0]
    } else {
        let length = f64::from((dx * dx + dy * dy).sqrt() as f32);
        [(dx / length) as f32, (dy / length) as f32]
    };
    let d = [f64::from(direction[0]), f64::from(direction[1])];
    let side = [-d[1], d[0]];
    let half_length = f64::from(SHADOW_HALF_LENGTH);
    let half_width = f64::from(SHADOW_HALF_WIDTH);
    let front = [
        f64::from(a[0]) + d[0] * half_length,
        f64::from(a[1]) + d[1] * half_length,
    ];
    let back = [
        f64::from(b[0]) - d[0] * half_length,
        f64::from(b[1]) - d[1] * half_length,
    ];
    let corner = |base: [f64; 2], sign: f64| -> [f32; 3] {
        [
            (base[0] + side[0] * half_width * sign) as f32,
            (base[1] + side[1] * half_width * sign) as f32,
            b[2],
        ]
    };
    let queries = [
        corner(front, -1.0),
        corner(front, 1.0),
        corner(back, 1.0),
        corner(back, -1.0),
    ];
    let positions = std::array::from_fn(|i| {
        [
            queries[i][0],
            queries[i][1],
            (f64::from(heights[i]) + f64::from(SHADOW_LIFT)) as f32,
        ]
    });
    (direction, queries, positions)
}

/// The longest a load is waited for before the race starts without its
/// scene (seconds of game time).
const LOAD_PATIENCE: f32 = 3.0;
/// The longest the ground at the start line is waited for.
const GROUND_PATIENCE: f32 = 1.0;

enum Stage {
    Off,
    Loading(crate::nis_bundle::Loader<Prepared>),
    Playing(Box<Intro>),
    /// Released to the race, on to its full end.
    Tail(Box<Intro>),
    Done,
}

/// What a frame of the director gives the race.
#[derive(Clone, Debug, Default)]
pub struct Update {
    /// The scene has the race: the countdown waits and the HUD is hidden.
    pub holding: bool,
    /// The scene is on screen: its camera, and its letterbox.
    pub camera: Option<View>,
    /// The cars the scene placed this frame.
    pub poses: Vec<CarPose>,
    /// The same with each controller's count, for the cars' mover
    /// (`nis_mover`): a skip's first, at count 0.
    pub targets: Vec<CarTarget>,
    /// The frame the scene hands the race back: the countdown interval the
    /// scene sets, if it sets one.
    pub released: Option<Option<f32>>,
    /// The frame the scene starts: its `IntroNis` number and the camera the
    /// selector chose, for its speech's request (N49, `0x484510`).
    pub started: Option<(u32, u32)>,
    /// What the scene's events asked of the race this frame, from its start
    /// to its full end.
    pub actions: nis_actions::Frame,
    /// The player's engine as the scene's sound control plays it, revs and
    /// throttle 0 to 1, while the scene holds the race (ours: the race's
    /// own engine from the release).
    pub engine: Option<(f32, f32)>,
}

/// Plays a race's intro from its load to its end.
pub struct Director {
    stage: Stage,
    /// The actors' decoded textures, for the runtime to upload once
    /// ([`Director::take_actor_textures`]).
    actor_textures: Vec<(u32, crate::world_texture_decode::DecodedWorldTexture)>,
    line: ([f32; 3], u16),
    /// Each race car's role, the player's first ([`Intro::with_roles`]).
    roles: Vec<i8>,
    waited: f32,
    skip: bool,
    skipped: bool,
    lines: Vec<String>,
    /// The player's car's speed, m/s, for the scene's end (`0x43B4E0`).
    player_speed: f32,
    /// By race car, which have an engine voice for the scene's sound
    /// control ([`Director::set_voiced`]); the player's alone by default.
    voiced: [bool; 8],
    /// A race-end scene (`nis_ending`, the scene manager's `+0x20`/`+0x28`
    /// pair, not the intro's `+0x8`/`+0x10`): no skip (`0x43B460` reads
    /// `+0x10` alone), no end of its own (`0x43ABC0` runs its clock past the
    /// end and only `0x43B640`, as the race controller leaves its post-race
    /// state, unloads it), the world held while it is loaded (`0x4099B0`
    /// at its start, `0x409A30` at its stop).
    ending: bool,
    /// The scene was read and started (`0x43BAA0`).
    played: bool,
    /// A race-end scene's load ended with no scene held: the post-race
    /// state's fallback is due ([`Director::take_fallback`]).
    fallback: bool,
}

/// `0x47C490` while the race controller is in its LOADING state (1): every
/// car's engine idles, `+0x70` 1,000 (`0x47C4DF`) and no throttle, the
/// scene's sound control not called.
pub const LOADING_IDLE: (f32, f32) = (1000.0, 0.0);

impl Director {
    /// No intro.
    pub fn off() -> Director {
        Director {
            stage: Stage::Off,
            actor_textures: Vec::new(),
            line: ([0.0; 3], 0),
            roles: Vec::new(),
            waited: 0.0,
            skip: false,
            skipped: false,
            lines: Vec::new(),
            player_speed: 0.0,
            voiced: nis_actions::PLAYER_VOICE,
            ending: false,
            played: false,
            fallback: false,
        }
    }

    /// Starts the load for `request` on its own thread: `place` runs first
    /// on it (the runtime puts the thread on its cores), `root` the game's
    /// files, `line` the start line's place and angle word.
    pub fn begin(
        root: String,
        request: RaceRequest,
        line: ([f32; 3], u16),
        place: impl FnOnce() + Send + 'static,
    ) -> Director {
        let roles = request.cars.iter().map(|car| car.role).collect();
        Self::begin_roles(roles, line, move || {
            place();
            prepare(&root, &request)
        })
    }

    /// Starts a load that is not a race's pick (the dyno's scenes,
    /// `dyno_scene`): `work` makes the plan and reads its files on a thread
    /// of its own, for a scene of `cars` cars on the line `line`.
    pub fn begin_prepared(
        cars: usize,
        line: ([f32; 3], u16),
        work: impl FnOnce() -> Result<Prepared, String> + Send + 'static,
    ) -> Director {
        Self::begin_roles((0..cars).map(|i| i as i8 + 1).collect(), line, work)
    }

    /// The load for cars of these roles, the player's first.
    pub fn begin_roles(
        roles: Vec<i8>,
        line: ([f32; 3], u16),
        work: impl FnOnce() -> Result<Prepared, String> + Send + 'static,
    ) -> Director {
        let loader = crate::nis_bundle::Loader::spawn(work);
        Director {
            stage: Stage::Loading(loader),
            actor_textures: Vec::new(),
            line,
            roles,
            waited: 0.0,
            skip: false,
            skipped: false,
            lines: Vec::new(),
            player_speed: 0.0,
            voiced: nis_actions::PLAYER_VOICE,
            ending: false,
            played: false,
            fallback: false,
        }
    }

    /// A race-end scene's load (`nis_ending`): `roles` each race car's
    /// scene slot plus one, the player's first, on `line`.
    pub fn begin_ending(
        roles: Vec<i8>,
        line: ([f32; 3], u16),
        work: impl FnOnce() -> Result<Prepared, String> + Send + 'static,
    ) -> Director {
        let mut director = Self::begin_roles(roles, line, work);
        director.ending = true;
        director
    }

    /// Whether this is a race-end scene (`nis_ending`).
    pub fn ending(&self) -> bool {
        self.ending
    }

    /// Once, when a race-end scene's load has ended with no scene (none let
    /// by, none read, or not ready in time): the post-race state entered
    /// again with none held (`0x603FB4`, `0x430420`), its fallback due
    /// (`nis_ending::fallback`). Never after [`Director::end`].
    pub fn take_fallback(&mut self) -> bool {
        std::mem::take(&mut self.fallback)
    }

    /// By race car (0 the player, `c` the race's opponent `c - 1`), which
    /// have an engine voice: the scene's sound control is counted as
    /// applied on those (the player's always). Taken when the load
    /// completes.
    pub fn set_voiced(&mut self, voiced: [bool; 8]) {
        self.voiced = voiced;
        self.voiced[0] = true;
    }

    /// Whether a scene is loading or playing: it holds the countdown. A
    /// race-end scene holds from its load to its stop.
    pub fn holding(&self) -> bool {
        matches!(self.stage, Stage::Loading(_) | Stage::Playing(_))
            || (self.ending && matches!(self.stage, Stage::Tail(_)))
    }

    /// Whether a scene is on screen, to be skipped.
    pub fn playing(&self) -> bool {
        matches!(self.stage, Stage::Playing(_))
    }

    /// Whether the scene is still being read, its ground waited for or its
    /// start not yet made: a race-end scene's LOADING state (`0x6038E0`
    /// kind 5, until `0x43BAA0` has started it or found none and
    /// `0x827EA4` clears).
    pub fn loading(&self) -> bool {
        matches!(self.stage, Stage::Loading(_))
    }

    /// The input skips the camera phase; it takes hold on the next frame.
    /// A race-end scene has no skip (`0x43B460` needs the manager's
    /// `+0x10`, the intro's).
    pub fn skip(&mut self) {
        if self.playing() && !self.ending {
            self.skip = true;
        }
    }

    /// The scene dropped where it stands, loading, playing or on its tail:
    /// the race controller's Restart (`0x603EB0` code 9, `0x604115`), as
    /// its other exits, first unloads the scene manager's scene (`0x43B640`
    /// on `0x827E88`: the playing byte `+0x1C` cleared, the held scene
    /// `+0x28` unloaded, `0x43B1F0`) and only then reloads the race
    /// (`0x603DE0`). Nothing of it, its gas, its revs or its effects, plays
    /// on into the restarted countdown.
    pub fn end(&mut self) {
        self.fallback = false;
        let why = if self.ending {
            "the post-race pages left (0x43B640)"
        } else {
            "the race restarted"
        };
        match &self.stage {
            Stage::Playing(intro) | Stage::Tail(intro) => self.lines.push(format!(
                "dropped at {:.2} s of {:.2} s, {why}: {} event records due, {} persistent effects asked; {}",
                intro.scene.elapsed,
                intro.scene.timing.end,
                intro.tally.records,
                intro.tally.reissued,
                intro.actions.describe(),
            )),
            Stage::Loading(_) => self.lines.push(format!("dropped while loading, {why}")),
            Stage::Off | Stage::Done => return,
        }
        self.skip = false;
        self.stage = Stage::Done;
    }

    /// The player's car's speed this frame, m/s: above 40 the scene ends
    /// (`0x43B4E0`).
    pub fn set_player_speed(&mut self, speed: f32) {
        self.player_speed = speed;
    }

    /// The actors' textures the load decoded, once; the runtime uploads
    /// them and keeps them by hash for [`Director::actor_draws`].
    pub fn take_actor_textures(
        &mut self,
    ) -> Vec<(u32, crate::world_texture_decode::DecodedWorldTexture)> {
        std::mem::take(&mut self.actor_textures)
    }

    /// The playing scene's actors, skinned for this frame into `out`; none
    /// when no scene plays (see [`Intro::actor_draws_into`]).
    pub fn actor_draws_into(
        &self,
        crowd: bool,
        sees: &dyn Fn([f32; 3], f32) -> bool,
        out: &mut ActorDraws,
    ) {
        match &self.stage {
            Stage::Playing(intro) | Stage::Tail(intro) => intro.actor_draws_into(crowd, sees, out),
            _ => out.clear(),
        }
    }

    /// The flag girls' burning hands this frame; none when no scene plays.
    pub fn hand_flares(&self) -> Vec<HandFlare> {
        match &self.stage {
            Stage::Playing(intro) | Stage::Tail(intro) => intro.hand_flares(),
            _ => Vec::new(),
        }
    }

    /// The actors' shadow quads this frame, world-space corners in the
    /// draw's order.
    pub fn actor_shadows(&self) -> Vec<[[f32; 3]; 4]> {
        match &self.stage {
            Stage::Playing(intro) | Stage::Tail(intro) => intro
                .actors
                .as_ref()
                .map(|play| play.shadows.iter().flatten().copied().collect())
                .unwrap_or_default(),
            _ => Vec::new(),
        }
    }

    /// Whether a scene is on, from its load to its full end.
    pub fn active(&self) -> bool {
        !matches!(self.stage, Stage::Off | Stage::Done)
    }

    /// The lines for the run log since the last call.
    pub fn take_log(&mut self) -> Vec<String> {
        std::mem::take(&mut self.lines)
    }

    /// One frame of `dt` game seconds. `ground` is the world's height under
    /// a point (`None` where it is not loaded).
    pub fn update(&mut self, dt: f32, ground: &dyn Fn([f32; 3]) -> Option<f32>) -> Update {
        self.waited += dt.max(0.0);
        let mut started = None;
        if let Stage::Loading(loader) = &mut self.stage {
            match loader.poll() {
                None if self.waited > LOAD_PATIENCE => {
                    self.lines.push(format!(
                        "not ready after {:.1} s: {}",
                        self.waited,
                        if self.ending {
                            "the post-race state goes on without it"
                        } else {
                            "the race starts without it"
                        }
                    ));
                    self.stage = Stage::Done;
                    self.fallback = self.ending;
                }
                None => {
                    // A race-end scene's load is the race controller's
                    // LOADING state: every engine idles.
                    return Update {
                        holding: true,
                        engine: self.ending.then_some(LOADING_IDLE),
                        ..Update::default()
                    };
                }
                Some(Err(message)) => {
                    self.lines.push(message.clone());
                    self.stage = Stage::Done;
                    self.fallback = self.ending;
                }
                Some(Ok(_)) => {
                    // The scene's origin is the line at the ground's height
                    // there; the ground is waited for a moment, then the
                    // marker's own height stands in.
                    let (position, angle) = self.line;
                    let height = ground([position[0], position[1], position[2] + 2.0]);
                    if height.is_none() && self.waited < GROUND_PATIENCE {
                        return Update {
                            holding: true,
                            engine: self.ending.then_some(LOADING_IDLE),
                            ..Update::default()
                        };
                    }
                    let Some(Ok(mut prepared)) = loader.take() else {
                        self.stage = Stage::Done;
                        return Update::default();
                    };
                    self.actor_textures = std::mem::take(&mut prepared.loaded.textures);
                    started = Some((prepared.plan.scene, prepared.plan.camera));
                    if let Some(roles) = prepared.plan.roles.clone() {
                        self.roles = roles;
                    }
                    let intro = Intro::with_roles(
                        prepared.plan,
                        prepared.loaded,
                        (
                            [position[0], position[1]],
                            angle,
                            height.unwrap_or(position[2]),
                        ),
                        &self.roles,
                        self.voiced,
                    );
                    self.lines.push(format!(
                        "{} ({:.0} ms on its thread, {} KB read{}); actors: {}",
                        intro.describe(),
                        prepared.millis,
                        intro.bytes / 1024,
                        if height.is_none() {
                            ", the marker's height for the origin"
                        } else {
                            ""
                        },
                        intro.actor_note
                    ));
                    self.waited = 0.0;
                    self.played = true;
                    self.stage = Stage::Playing(Box::new(intro));
                }
            }
        }
        if let Stage::Tail(intro) = &mut self.stage {
            let (tick, actions) = intro.tail(dt);
            if self.ending {
                // Loaded until the post-race state is left ([`Director::end`]):
                // its clock on, its actors standing, the world held, and
                // every car's engine on its sound control (`0x47C490` reads
                // the held scene, `0x430420`, not its clock).
                return Update {
                    holding: true,
                    engine: actions.player_engine(),
                    actions,
                    ..Update::default()
                };
            }
            if intro.scene.over(self.player_speed) {
                self.lines.push(format!(
                    "full end at {:.2} s of {:.2} s{}: {} event records due, {} persistent effects asked; {}",
                    tick.elapsed,
                    intro.scene.timing.end,
                    if tick.done { "" } else { ", the player's car past 40 m/s" },
                    intro.tally.records,
                    intro.tally.reissued,
                    intro.actions.describe(),
                ));
                self.stage = Stage::Done;
            }
            return Update {
                actions,
                ..Update::default()
            };
        }
        let Stage::Playing(intro) = &mut self.stage else {
            return Update::default();
        };
        let mut targets = Vec::new();
        if std::mem::take(&mut self.skip) {
            // The press's time: the skip seeks the scene to its
            // StartCountdown marker (`Scene::skip`).
            let at = intro.scene.elapsed;
            targets.extend(intro.skip());
            self.skipped = true;
            self.lines.push(format!(
                "skipped at {:.2} s of {:.2} s",
                at, intro.scene.timing.start
            ));
        }
        let step = intro.step(dt, ground);
        targets.extend(step.targets);
        let poses = targets.iter().map(|target| target.pose).collect();
        let released = step.released.then_some(intro.countdown_interval);
        let camera = step.camera;
        let engine = step.actions.player_engine();
        if step.released {
            self.lines.push(format!(
                "released at {:.2} s, {}: {} event records due, {} actions, {} persistent effects asked so far; countdown {} a count",
                step.tick.elapsed,
                if self.skipped { "skipped" } else { "played" },
                intro.tally.records,
                intro.tally.actions,
                intro.tally.reissued,
                intro
                    .countdown_interval
                    .map_or("unchanged".to_string(), |c| format!("{c:.3} s")),
            ));
            // On to the full end with the events only.
            if let Stage::Playing(intro) = std::mem::replace(&mut self.stage, Stage::Done) {
                self.stage = Stage::Tail(intro);
            }
        }
        Update {
            holding: true,
            camera,
            poses,
            targets,
            released,
            started,
            actions: step.actions,
            // A race-end scene's engines stay on its control past its
            // start frame: it holds the race until it is stopped.
            engine: if step.released && !self.ending {
                None
            } else {
                engine
            },
        }
    }
}

#[cfg(test)]
mod director_tests {
    use super::*;
    use crate::nis_bundle::game_file;
    use crate::test_track::parse_markers;

    fn cars(count: usize) -> Vec<RaceCar> {
        (0..count)
            .map(|i| RaceCar {
                kind: if i == 0 { 1 } else { 2 },
                role: i as i8 + 1,
                remote: false,
            })
            .collect()
    }

    fn setup(count: usize, class: i32) -> Option<(String, Director)> {
        let markers_path = game_file("TRACKS/ROUTESL4RA/TrackPosMarkersAll.bin")?;
        let game = markers_path.rsplit_once("/TRACKS")?.0.to_string();
        let markers = parse_markers(&std::fs::read(&markers_path).ok()?);
        let line = start_line(&markers, 4001, false)?;
        let director = Director::begin(
            game.clone(),
            RaceRequest {
                cars: cars(count),
                track: 4001,
                track_class: class,
                backward: false,
                // Four cars: row 15 of 6, 15 and 16, IntroNis08's camera 2.
                seed: 1,
                crowd: true,
                suv: false,
                hydraulics: 0,
            },
            line,
            || {},
        );
        Some((game, director))
    }

    /// Frames of no game time until the load answers: a busy host's thread
    /// may be slow, and the director's patience is in game seconds.
    fn wait_for_load(director: &mut Director, ground: &dyn Fn([f32; 3]) -> Option<f32>) {
        for _ in 0..20_000 {
            if director.playing() || !director.holding() {
                return;
            }
            director.update(0.0, ground);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        panic!("the load never answered");
    }

    #[test]
    fn a_director_plays_a_race_and_hands_it_back() {
        let Some((_, mut director)) = setup(4, 1) else {
            return;
        };
        // The ground answers 10 m everywhere.
        let ground = |_: [f32; 3]| Some(10.0);
        wait_for_load(&mut director, &ground);
        assert!(director.playing());
        let mut camera_frames = 0;
        let mut engine_frames = 0;
        let mut effects = 0;
        let mut released = None;
        for frame in 0..2_000 {
            let update = director.update(1.0 / 30.0, &ground);
            assert!(update.holding);
            if update.camera.is_some() {
                camera_frames += 1;
            }
            engine_frames += usize::from(update.engine.is_some());
            effects += update.actions.effects.len();
            if let Some(interval) = update.released {
                released = Some((frame, interval));
                break;
            }
        }
        let (_, interval) = released.expect("the scene hands the race back");
        assert!((interval.unwrap() - 0.8889).abs() < 1.0e-3);
        assert!((178..=182).contains(&camera_frames), "{camera_frames}");
        // The player's car is scene car 1: its sound control every frame.
        assert!(engine_frames >= camera_frames - 1, "{engine_frames}");
        assert!(!director.holding());
        assert!(director.active());
        // On to the full end with the events alone.
        let mut tail = 0;
        while director.active() && tail < 2_000 {
            let update = director.update(1.0 / 30.0, &ground);
            assert!(!update.holding && update.camera.is_none() && update.engine.is_none());
            effects += update.actions.effects.len();
            tail += 1;
        }
        assert!(!director.active());
        let log = director.take_log().join(" | ");
        eprintln!("{log} | {effects} effects, {tail} frames past the release");
        assert!(
            log.contains("IntroNis08")
                && log.contains("released at")
                && log.contains("full end at"),
            "{log}"
        );
    }

    #[test]
    fn a_skip_hands_the_race_back_in_a_frame() {
        let Some((_, mut director)) = setup(3, 1) else {
            return;
        };
        let ground = |_: [f32; 3]| Some(10.0);
        wait_for_load(&mut director, &ground);
        assert!(director.playing());
        director.update(1.0 / 30.0, &ground);
        director.skip();
        let update = director.update(1.0 / 30.0, &ground);
        assert!(update.released.is_some());
        assert_eq!(update.poses.iter().map(|p| p.car).max(), Some(2));
        // The press's time, one 1/30 s update in, not the marker's.
        assert!(director
            .take_log()
            .join(" ")
            .contains("skipped at 0.03 s of"));
        assert!(!director.holding());
    }

    /// A Restart taken on the scene's tail drops it (`0x43B640` before
    /// `0x603DE0`): no frame of it after, so no racer's engine is the
    /// scene's through the restarted countdown.
    #[test]
    fn a_restart_drops_the_scene_on_its_tail() {
        let Some((_, mut director)) = setup(4, 1) else {
            return;
        };
        director.set_voiced([true; 8]);
        let ground = |_: [f32; 3]| Some(10.0);
        wait_for_load(&mut director, &ground);
        director.update(1.0 / 30.0, &ground);
        director.skip();
        assert!(director.update(1.0 / 30.0, &ground).released.is_some());
        director.update(1.0 / 30.0, &ground);
        assert!(director.active() && !director.holding());
        director.end();
        assert!(!director.active() && !director.holding() && !director.playing());
        let update = director.update(1.0 / 30.0, &ground);
        assert!(!update.holding && update.camera.is_none() && update.released.is_none());
        assert!(update.actions.effects.is_empty());
        assert!((0..8).all(|car| update.actions.engine_of(car).is_none()));
        let log = director.take_log().join(" | ");
        assert!(
            log.contains("dropped at") && !log.contains("full end at"),
            "{log}"
        );
        // A second end, or one with no scene, logs nothing.
        director.end();
        Director::off().end();
        assert!(director.take_log().is_empty());
    }

    #[test]
    fn a_race_with_no_scene_starts_as_before() {
        // Six cars on a circuit fit none of the rows.
        let Some((_, mut director)) = setup(6, 1) else {
            return;
        };
        let ground = |_: [f32; 3]| Some(10.0);
        wait_for_load(&mut director, &ground);
        let update = director.update(0.0, &ground);
        assert!(!update.holding && update.camera.is_none() && update.released.is_none());
        assert!(director
            .take_log()
            .join(" ")
            .contains("fit none of the 42 rows"));
    }
}
