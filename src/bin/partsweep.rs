//! Does every part the shops sell draw? For each player car (the SUVs too),
//! every row the shops offer it is fitted as the shop fits it, the car built
//! (`player_car::CarSource::build`) and its `GLOBALB.BUN` textures bound as
//! `main.rs` binds them, and what came out is asked:
//!
//! - whether the original lists a part the port does not
//!   (`reward_choices::query`), or the port one the original does not;
//! - whether each solid the part names is in the geometry it comes from,
//!   its level of detail A among them, and whether A is the one drawn;
//! - whether the part changes the car at all, adds a face, adds one far
//!   from the car or moves its slot's box far from the stock part's;
//! - whether a texture a new face binds is in a pack, and whether any texel
//!   of it that the face shows is drawn: the alpha test's (over 95 of 255)
//!   on coverage, any alpha on what blends or adds, all of it otherwise.
//!
//! The rows: the Body shop's slots with the carbon fibre ones and the two
//! conversions; the engine's and the brakes' performance looks; the Car
//! Specialties' tints, split hoods, doors, trunk audio and neon; the
//! Graphics shop's component paints, vinyls and decals by zone, layout and
//! wide body. The rims and spinners are `rimprobe`'s. Then the racers: the
//! original's random and free-roam dresses and the 32 presets
//! (`racer_dress`), built with their levels B, C and D.
//!
//! `--solids TEXT` lists instead every solid whose name holds `TEXT` or that
//! binds the texture hash it spells, with its runs, out of the cars named or
//! the shared folders named (`AUDIO`).
//!
//! Usage: `partsweep [--racers N] [--only body,look,spec,paint,vinyl,decal,racer,preset,traffic,matrix,moved]
//! [CAR ...]`, from the folder holding `nfsu2/`. `N` dresses a car and
//! kind, 12 by default. Findings print by class, each with its cars.

#![allow(dead_code)]

#[path = "../ai_driver_tables.rs"]
mod ai_driver_tables;
#[path = "../ai_opponent_car.rs"]
mod ai_opponent_car;
#[path = "../ai_planner_tables.rs"]
mod ai_planner_tables;
#[path = "../ai_steering.rs"]
mod ai_steering;
#[path = "../car_body.rs"]
mod car_body;
#[path = "../car_carbon.rs"]
mod car_carbon;
#[path = "../car_damage.rs"]
mod car_damage;
#[path = "../car_decals.rs"]
mod car_decals;
#[path = "../car_hood.rs"]
mod car_hood;
#[path = "../car_hull.rs"]
mod car_hull;
#[path = "../car_light.rs"]
mod car_light;
#[path = "../car_lod.rs"]
mod car_lod;
#[path = "../car_markers.rs"]
mod car_markers;
#[path = "../car_materials.rs"]
mod car_materials;
#[path = "../car_openings.rs"]
mod car_openings;
#[path = "../car_paint.rs"]
mod car_paint;
#[path = "../car_parts_db.rs"]
mod car_parts_db;
#[path = "../car_rating.rs"]
mod car_rating;
#[path = "../car_rims.rs"]
mod car_rims;
#[path = "../car_specialties.rs"]
mod car_specialties;
#[path = "../car_suspension.rs"]
mod car_suspension;
#[path = "../car_trunk_audio.rs"]
mod car_trunk_audio;
#[path = "../car_tuning.rs"]
mod car_tuning;
#[path = "../car_upgrades.rs"]
mod car_upgrades;
#[path = "../car_vinyls.rs"]
mod car_vinyls;
#[path = "../career.rs"]
mod career;
#[path = "../geometry_pieces.rs"]
mod geometry_pieces;
#[path = "../language.rs"]
mod language;
/// `career`'s one call into the movies, which would pull the sound in.
mod movie_queue {
    pub fn shop_row_movie(_: &[u8]) -> String {
        String::new()
    }
}
#[path = "../player_car.rs"]
mod player_car;
#[path = "../racer_dress.rs"]
mod racer_dress;
#[path = "../reward_choices.rs"]
mod reward_choices;
#[path = "../shop_prices.rs"]
mod shop_prices;
#[path = "../sky.rs"]
mod sky;
#[path = "../sms_data.rs"]
mod sms_data;
/// `car_upgrades`' race modes, which would pull the races in: no car here
/// is tuned for one.
mod test_track {
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Mode {}
    pub fn race_mode(_: &mut [u8], _: Mode, _: &[f32], _: usize) -> Option<usize> {
        None
    }
}
#[path = "../world_anim.rs"]
mod world_anim;
#[path = "../world_texture_decode.rs"]
mod world_texture_decode;
#[path = "../world_tpk.rs"]
mod world_tpk;

use car_body::{BodySlot, Fitted};
use car_materials::TextureAlpha;
use player_car::{CarSource, CarTriangle, GlobalTexture, PlayerCarAsset};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// The alpha test's reference (`cutout_f.cg`).
const ALPHA_REF: u8 = 95;

/// What a global pack holds for a hash.
#[derive(Clone)]
enum Global {
    Image(Arc<Image>),
    Flat([u8; 3]),
}

struct Image {
    width: usize,
    height: usize,
    rgba: Vec<u8>,
    alpha: TextureAlpha,
}

/// What every car is swept against.
struct World {
    globalb: Vec<u8>,
    packs: Vec<Vec<u8>>,
    globals: Mutex<HashMap<u32, Option<Global>>>,
    db: car_parts_db::PartsDatabase,
    owners: car_parts_db::OwnerTable,
    paints: car_paint::Catalogue,
    materials: HashSet<u32>,
    /// Each shared folder's solids: hash, name and triangles.
    folders: HashMap<String, HashMap<u32, (String, usize)>>,
    /// The hashes of `CARS/TEXTURES.BIN`.
    decal_textures: HashMap<u32, bool>,
    findings: Mutex<BTreeMap<(String, String), BTreeSet<String>>>,
    rows: Mutex<BTreeMap<String, usize>>,
}

impl World {
    fn find(&self, class: &str, what: String, car: &str) {
        self.findings
            .lock()
            .unwrap()
            .entry((class.to_string(), what))
            .or_default()
            .insert(car.to_string());
    }

    fn count(&self, row: &str, rows: usize) {
        *self
            .rows
            .lock()
            .unwrap()
            .entry(row.to_string())
            .or_default() += rows;
    }

    fn global(&self, hash: u32) -> Option<Global> {
        if let Some(known) = self.globals.lock().unwrap().get(&hash) {
            return known.clone();
        }
        let found = world_texture_decode::find_in_packs(&self.packs, hash).and_then(|decoded| {
            let rgba = decoded.rgba_for_upload().ok()?.into_owned();
            if car_materials::carries_an_image(&rgba) {
                Some(Global::Image(Arc::new(Image {
                    width: usize::from(decoded.width),
                    height: usize::from(decoded.height),
                    alpha: car_materials::texture_alpha(hash, &rgba),
                    rgba,
                })))
            } else {
                decoded.mean_rgb().map(Global::Flat)
            }
        });
        self.globals.lock().unwrap().insert(hash, found.clone());
        found
    }
}

/// A run as drawn: its model, the texture its solid names, the texture it
/// binds and its shader.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Key {
    model: &'static str,
    named: u32,
    bound: u32,
    shader: u16,
}

/// The decal layouts' slots in the parts database.
const DECAL_SLOTS: std::ops::RangeInclusive<usize> = 52..=62;

#[derive(Clone, Copy, Debug, Default)]
struct Run {
    faces: usize,
    /// Faces of which no texel sampled is drawn.
    unseen: usize,
    /// Its texture is in no pack.
    absent: bool,
    /// How its texture draws, its brightest colour and its most alpha.
    sheet: Option<(TextureAlpha, u8, u8)>,
    /// Its texture is an added sheet wholly black or wholly clear, which
    /// adds nothing (its colour by its alpha, `0x5BCC30`): a lamp's
    /// `_GLASS_OFF` its maker left empty, the original's own.
    black: bool,
}

/// A build read: its runs, a signature of its faces, and its box.
struct Read {
    runs: BTreeMap<Key, Run>,
    signature: u64,
    faces: usize,
}

fn mix(hash: &mut u64, value: u64) {
    *hash = (*hash ^ value).wrapping_mul(0x0000_0100_0000_01B3);
}

/// Every model of a car, by name.
fn models(asset: &PlayerCarAsset) -> Vec<(&'static str, &Vec<CarTriangle>)> {
    let mut out = vec![
        ("body", &asset.body_model),
        ("hood", &asset.hood_model),
        ("hood_half", &asset.hood_half_model),
        ("trunk", &asset.opening_models[0]),
        ("left_door", &asset.opening_models[1]),
        ("right_door", &asset.opening_models[2]),
        ("engine", &asset.engine_model),
        ("audio_empty", &asset.audio_models[0]),
        ("audio_fitted", &asset.audio_models[1]),
        ("wheel", &asset.wheel_model),
        ("brake", &asset.brake_model),
        ("rear_brake", &asset.rear_brake_model),
        ("spinner", &asset.spinner_model),
        ("decals", &asset.decal_model),
        ("hood_decals", &asset.opening_decal_models[0]),
        ("trunk_decals", &asset.opening_decal_models[1]),
        ("left_door_decals", &asset.opening_decal_models[2]),
        ("right_door_decals", &asset.opening_decal_models[3]),
    ];
    const LEVELS: [[&str; 6]; 3] = [
        [
            "B body",
            "B wheel",
            "B spinner",
            "B brake",
            "B rear_brake",
            "B decals",
        ],
        [
            "C body",
            "C wheel",
            "C spinner",
            "C brake",
            "C rear_brake",
            "C decals",
        ],
        [
            "D body",
            "D wheel",
            "D spinner",
            "D brake",
            "D rear_brake",
            "D decals",
        ],
    ];
    for (level, names) in asset.levels.iter().zip(LEVELS) {
        for (model, name) in level.models().into_iter().zip(names) {
            out.push((name, model));
        }
    }
    out
}

/// The asset's `GLOBALB.BUN` textures bound as `car_gpu_textures` binds
/// them: the slots past the car's own.
fn bind(world: &World, asset: &mut PlayerCarAsset) -> (Vec<Arc<Image>>, Vec<u32>, BTreeSet<u32>) {
    let mut images = Vec::new();
    let mut hashes = Vec::new();
    let mut flats = BTreeSet::new();
    let mut found = BTreeMap::new();
    for hash in asset.wanted_global_textures() {
        match world.global(hash) {
            Some(Global::Image(image)) => {
                found.insert(
                    hash,
                    GlobalTexture::Bound(asset.textures.len() + images.len()),
                );
                images.push(image);
                hashes.push(hash);
            }
            Some(Global::Flat(colour)) => {
                found.insert(hash, GlobalTexture::Flat(colour));
                flats.insert(hash);
            }
            None => {}
        }
    }
    asset.bind_global_textures(&found);
    (images, hashes, flats)
}

/// Whether any of a face's texels is drawn: 45 points of it, its corners
/// among them.
fn seen(triangle: &CarTriangle, image: &Image) -> bool {
    if matches!(image.alpha, TextureAlpha::Whole | TextureAlpha::Gloss) {
        return true;
    }
    const N: usize = 8;
    for i in 0..=N {
        for j in 0..=N - i {
            let (a, b) = (i as f32 / N as f32, j as f32 / N as f32);
            let c = 1.0 - a - b;
            let uv: [f32; 2] = std::array::from_fn(|k| {
                a * triangle.uv[0][k] + b * triangle.uv[1][k] + c * triangle.uv[2][k]
            });
            let texel = |value: f32, size: usize| {
                ((value.rem_euclid(1.0) * size as f32) as usize).min(size - 1)
            };
            let at = (texel(uv[1], image.height) * image.width + texel(uv[0], image.width)) * 4;
            let Some(texel) = image.rgba.get(at..at + 4) else {
                continue;
            };
            let drawn = match image.alpha {
                TextureAlpha::Coverage => texel[3] > ALPHA_REF,
                TextureAlpha::Over => texel[3] > 0,
                TextureAlpha::Added => texel[3] > 0 && texel[..3].iter().any(|&c| c > 0),
                _ => true,
            };
            if drawn {
                return true;
            }
        }
    }
    false
}

/// Binds and reads a build.
fn read(world: &World, asset: &mut PlayerCarAsset) -> Read {
    let own = asset.textures.len();
    let (globals, global_hashes, flats) = bind(world, asset);
    let images: Vec<Arc<Image>> = asset
        .textures
        .iter()
        .map(|texture| {
            let alpha = car_materials::texture_alpha_in_pack(
                texture.hash.0,
                &texture.rgba,
                asset.blends.get(&texture.hash.0).copied(),
            );
            Arc::new(Image {
                width: texture.width as usize,
                height: texture.height as usize,
                rgba: if matches!(alpha, TextureAlpha::Whole | TextureAlpha::Gloss) {
                    Vec::new()
                } else {
                    texture.rgba.clone()
                },
                alpha,
            })
        })
        .chain(globals)
        .collect();
    let sheets: Vec<(TextureAlpha, u8, u8)> = images
        .iter()
        .map(|image| {
            let texels = image.rgba.chunks_exact(4);
            (
                image.alpha,
                texels
                    .clone()
                    .flat_map(|t| &t[..3])
                    .copied()
                    .max()
                    .unwrap_or(0),
                texels.map(|t| t[3]).max().unwrap_or(0),
            )
        })
        .collect();
    let blacks: Vec<bool> = images
        .iter()
        .map(|image| {
            image
                .rgba
                .chunks_exact(4)
                .all(|texel| texel[3] == 0 || texel[..3].iter().all(|&c| c == 0))
        })
        .collect();
    // A texture's name carries what was painted into it.
    let names: Vec<u64> = asset
        .textures
        .iter()
        .map(|texture| {
            let mut hash = u64::from(texture.hash.0);
            if !texture.name.contains("_SKIN#") {
                for byte in texture.name.bytes() {
                    mix(&mut hash, u64::from(byte));
                }
            }
            hash
        })
        .chain(global_hashes.iter().map(|&hash| u64::from(hash)))
        .collect();
    let mut runs = BTreeMap::<Key, Run>::new();
    let mut signature = 0xCBF2_9CE4_8422_2325u64;
    let mut faces = 0;
    for (model, triangles) in models(asset) {
        // Order within a model follows the texture slots, which a texture
        // more moves: each face's own hash, added up.
        let mut sum = 0u64;
        for triangle in triangles {
            let bound = triangle.texture.map_or(0, |slot| {
                if slot < own {
                    asset.textures[slot].hash.0
                } else {
                    global_hashes[slot - own]
                }
            });
            let key = Key {
                model,
                named: triangle.texture_hash,
                bound,
                shader: triangle.shader,
            };
            let run = runs.entry(key).or_default();
            run.faces += 1;
            faces += 1;
            match triangle.texture {
                Some(slot) => {
                    run.unseen += usize::from(!seen(triangle, &images[slot]));
                    run.sheet = Some(sheets[slot]);
                    run.black = images[slot].alpha == TextureAlpha::Added
                        && !images[slot].rgba.is_empty()
                        && blacks[slot];
                }
                None => {
                    run.absent = triangle.texture_hash != 0
                        && triangle.surface != car_materials::SurfaceClass::Glass
                        && !flats.contains(&triangle.texture_hash);
                }
            }
            let mut face = 0xCBF2_9CE4_8422_2325u64;
            for corner in 0..3 {
                for value in triangle.p[corner].iter().chain(&triangle.uv[corner]) {
                    mix(&mut face, u64::from(value.to_bits()));
                }
            }
            mix(&mut face, u64::from(triangle.shader));
            mix(&mut face, triangle.texture.map_or(0, |slot| names[slot]));
            for byte in triangle.base_color {
                mix(&mut face, u64::from(byte));
            }
            sum = sum.wrapping_add(face);
        }
        mix(&mut signature, sum);
        mix(&mut signature, triangles.len() as u64);
    }
    Read {
        runs,
        signature,
        faces,
    }
}

/// The runs `new` has and `old` has not (or fewer faces of), reported.
fn new_runs(world: &World, car: &str, what: &str, old: &Read, new: &Read) {
    for (key, run) in &new.runs {
        let before = old.runs.get(key).copied().unwrap_or_default();
        if run.absent && !before.absent {
            world.find(
                "texture in no pack",
                format!("{:08X} in {} ({what})", key.named, key.model),
                car,
            );
        }
        if run.black && !before.black {
            world.find(
                "an added sheet that adds nothing",
                format!("{:08X} as {:08X}", key.named, key.bound),
                car,
            );
        } else if run.faces > before.faces && run.unseen > before.unseen && run.unseen == run.faces
        {
            world.find(
                "every texel clear",
                format!(
                    "{:08X} as {:08X} in {}, {} faces, {:?} ({what})",
                    key.named, key.bound, key.model, run.faces, run.sheet
                ),
                car,
            );
        }
    }
}

/// A solid of a geometry: its name and its triangles, by full-name hash.
fn solids(bytes: &[u8]) -> HashMap<u32, (String, usize)> {
    let headers = car_markers::solid_headers(bytes);
    let Ok(parts) = gizmo_nfs::parse_geometry(bytes) else {
        return HashMap::new();
    };
    let names: Vec<&str> = parts.iter().map(|part| part.name.as_str()).collect();
    let hashes = car_body::part_hashes(&names, &headers);
    let mut out: HashMap<u32, (String, usize)> = headers
        .iter()
        .map(|header| (header.hash, (header.name.clone(), 0)))
        .collect();
    for (hash, part) in hashes.iter().zip(&parts) {
        out.insert(*hash, (part.name.clone(), part.triangle_count()));
    }
    out
}

struct Sweep<'a> {
    world: &'a World,
    name: String,
    model: usize,
    source: CarSource,
    solids: HashMap<u32, (String, usize)>,
    /// Each solid's textures, by run.
    runs: HashMap<u32, Vec<u32>>,
    stock: Read,
    stock_boxes: [Option<([f32; 3], [f32; 3])>; car_body::SLOT_COUNT],
    bounds: ([f32; 3], [f32; 3]),
}

impl<'a> Sweep<'a> {
    fn open(world: &'a World, model: usize, name: &str, racer: bool) -> Option<Self> {
        let dir = format!("nfsu2/CARS/{name}");
        let mut source = CarSource::read(
            &format!("{dir}/GEOMETRY.BIN"),
            &format!("{dir}/TEXTURES.BIN"),
            &world.globalb,
            name,
        )
        .ok()?;
        if racer {
            source.set_levels(&world.globalb);
        } else {
            source.set_openings(&world.globalb);
        }
        let mut asset = match source.build(&Fitted::default()) {
            Ok(asset) => asset,
            Err(error) => {
                world.find("does not build", format!("stock: {error}"), name);
                return None;
            }
        };
        let geometry = std::fs::read(format!("{dir}/GEOMETRY.BIN")).ok()?;
        let stock = read(world, &mut asset);
        let empty = Read {
            runs: BTreeMap::new(),
            signature: 0,
            faces: 0,
        };
        new_runs(world, name, "stock", &empty, &stock);
        // Which level each solid of the stock car is (a racer's build names
        // them).
        if let Some(level) = asset.levels.first() {
            let parts = gizmo_nfs::parse_geometry(&geometry).ok()?;
            let headers = car_markers::solid_headers(&geometry);
            let names: Vec<&str> = parts.iter().map(|part| part.name.as_str()).collect();
            let hashes = car_body::part_hashes(&names, &headers);
            let held: HashSet<u32> = hashes.iter().copied().collect();
            let families = car_lod::Families::build(
                &world.db,
                &world.owners,
                car_parts_db::bstring_hash(name),
                &held,
            );
            // And the stock parts' solids it does not draw.
            for slot in 0..car_lod::SLOTS {
                let stock = reward_choices::query(&world.db, &world.owners, name, slot as u32, 0);
                let Some(&part) = stock.first() else {
                    continue;
                };
                for row in 0..2 {
                    // The decal layouts draw with a decal on them alone.
                    if DECAL_SLOTS.contains(&slot)
                        || !car_lod::drawn(slot, row, 0, false)
                            && !car_lod::SPECIALTY.contains(&slot)
                    {
                        continue;
                    }
                    let Some(hash) = world
                        .db
                        .owner_lod_hash(&world.db.parts[part], row == 1, 0)
                        .filter(|hash| held.contains(hash))
                    else {
                        continue;
                    };
                    if !level.solids.iter().any(|&(_, a)| hashes[a] == hash) {
                        let at = hashes.iter().position(|&known| known == hash).unwrap_or(0);
                        world.find(
                            "a stock solid not drawn",
                            format!(
                                "slot {slot} row {row} {} of {} faces",
                                parts[at].name.replace(name, "<CAR>"),
                                parts[at].triangle_count()
                            ),
                            name,
                        );
                    }
                }
            }
            for &(_, a) in &level.solids {
                match families.find(hashes[a]) {
                    Some((family, level)) if level != 0 => world.find(
                        "a level drawn that is not A",
                        format!(
                            "stock slot {} row {}: {} ({})",
                            family.slot,
                            family.row,
                            ["A", "B", "C", "D"][level],
                            parts[a].name
                        ),
                        name,
                    ),
                    _ => {}
                }
            }
        }
        Some(Self {
            world,
            name: name.to_string(),
            model,
            source,
            solids: solids(&geometry),
            runs: gizmo_nfs::parse_geometry(&geometry)
                .ok()
                .map(|parts| {
                    let headers = car_markers::solid_headers(&geometry);
                    let names: Vec<&str> = parts.iter().map(|part| part.name.as_str()).collect();
                    car_body::part_hashes(&names, &headers)
                        .into_iter()
                        .zip(&parts)
                        .map(|(hash, part)| {
                            (hash, part.materials.iter().map(|run| run.hash.0).collect())
                        })
                        .collect()
                })
                .unwrap_or_default(),
            stock,
            stock_boxes: asset.slot_boxes,
            bounds: (asset.body_bounds_min, asset.body_bounds_max),
        })
    }

    fn find(&self, class: &str, what: String) {
        self.world.find(class, what, &self.name);
    }

    /// The textures the first of `lods` the car holds binds.
    fn runs_of(&self, lods: &[u32; 4]) -> Vec<u32> {
        lods.iter()
            .find_map(|hash| self.runs.get(hash))
            .cloned()
            .unwrap_or_default()
    }

    /// A build, read against `old`.
    fn build(&mut self, what: &str, body: &Fitted, old: &Read) -> Option<(PlayerCarAsset, Read)> {
        match self.source.build(body) {
            Ok(mut asset) => {
                let read = read(self.world, &mut asset);
                new_runs(self.world, &self.name, what, old, &read);
                Some((asset, read))
            }
            Err(error) => {
                self.find("does not build", format!("{what}: {error}"));
                None
            }
        }
    }

    fn stock_read(&self) -> Read {
        Read {
            runs: self.stock.runs.clone(),
            signature: self.stock.signature,
            faces: self.stock.faces,
        }
    }

    fn body(&mut self) {
        let world = self.world;
        let stock = self.stock_read();
        for slot in BodySlot::ALL {
            let options = self.source.catalogue.options(slot).to_vec();
            world.count(&format!("body {}", slot.log()), options.len());
            // The original's list.
            let listed =
                reward_choices::query(&world.db, &world.owners, &self.name, slot.car_slot(), -1);
            for &part in &listed {
                let part = &world.db.parts[part];
                if !options.iter().any(|option| option.hash == part.hash) {
                    self.find(
                        "the original lists, the port does not",
                        format!(
                            "{} {} {:08X} level {} {}",
                            slot.log(),
                            world.db.name(part),
                            part.hash,
                            part.level(),
                            if world.db.attribute(part, car_parts_db::attr::CARBONFIBRE) == Some(1)
                            {
                                "carbon"
                            } else {
                                ""
                            }
                        ),
                    );
                }
            }
            for option in &options {
                if !listed
                    .iter()
                    .any(|&part| world.db.parts[part].hash == option.hash)
                {
                    self.find(
                        "the port lists, the original does not",
                        format!("{} {} {:08X}", slot.log(), option.label, option.hash),
                    );
                }
            }
            for (index, option) in options.iter().enumerate() {
                let what = format!(
                    "{} {} L{}{} {}",
                    slot.log(),
                    option.label,
                    option.level,
                    if option.carbon { " carbon" } else { "" },
                    option.solid.as_deref().unwrap_or("-"),
                );
                let generic = what.replace(&format!("{}_", self.name), "<CAR>_");
                // Its solids.
                let held = option
                    .folder
                    .as_ref()
                    .map_or(&self.solids, |folder| &world.folders[folder]);
                let mut lines = Vec::new();
                for (piece, lods) in option.pieces.iter().enumerate() {
                    let count = |lod: usize| held.get(&lods[lod]).map(|(_, faces)| *faces);
                    let any = (0..4).any(|lod| count(lod).is_some());
                    if !any {
                        lines.push(("solid not in the geometry", format!("piece {piece}")));
                    } else if count(0).is_none() {
                        lines.push((
                            "no level A in the geometry",
                            format!(
                                "piece {piece}, B {:?} C {:?} D {:?}",
                                count(1),
                                count(2),
                                count(3)
                            ),
                        ));
                    }
                }
                if option.pieces.is_empty() && option.level > 0 {
                    lines.push(("solid not in the geometry", "names none".to_string()));
                }
                for (class, line) in lines {
                    self.find(class, format!("{generic}: {line}"));
                }
                let mut body = Fitted::default();
                body.choice[slot.index()] = index;
                let Some((asset, new)) = self.build(&generic, &body, &stock) else {
                    continue;
                };
                if index != 0 && new.signature == stock.signature {
                    self.find("identical to stock", generic.clone());
                }
                self.placed(slot, option, &asset, &generic);
                // What the part carries: its neon's tubes, its exhausts'
                // seats, its lamps' markers and a split hood's halves.
                match slot {
                    BodySlot::FrontBumper
                    | BodySlot::RearBumper
                    | BodySlot::Skirt
                    | BodySlot::Widebody => {
                        let tubes = asset.effect_seats.neon.len();
                        if tubes < 3 {
                            self.find("neon tubes missing", format!("{generic}: {tubes}"));
                        }
                        if asset.effect_seats.exhausts.is_empty() {
                            self.find("no exhaust seat", generic.clone());
                        }
                    }
                    BodySlot::Headlights | BodySlot::Taillights => {
                        let markers = asset.lamp_markers.len();
                        if markers < 4 {
                            self.find("lamp markers", format!("{generic}: {markers}"));
                        }
                        let lens = if slot == BodySlot::Headlights {
                            &asset.headlight_model
                        } else {
                            &asset.brakelight_model
                        };
                        if lens.is_empty() {
                            self.find("a lamp with no lens to glow", generic.clone());
                        }
                    }
                    BodySlot::Hood => {
                        let own: usize = option
                            .pieces
                            .iter()
                            .filter_map(|lods| Some(self.solids.get(&lods[0])?.1))
                            .sum();
                        let unders = match option.split.as_ref() {
                            Some(split) => split.under_solids.clone(),
                            None => [Some(format!("{}_KIT00_HOOD_UNDER_A", self.name)), None],
                        };
                        let faces: usize = unders
                            .iter()
                            .flatten()
                            .filter_map(|under| self.solids.get(&car_parts_db::bstring_hash(under)))
                            .map(|(_, faces)| *faces)
                            .sum();
                        let drawn = asset.hood_model.len() + asset.hood_half_model.len();
                        if faces == 0 {
                            self.find("no hood underside in the file", generic.clone());
                        } else if drawn < own + faces {
                            self.find(
                                "a hood without its underside",
                                format!("{generic}: {drawn} of {own} and {faces}"),
                            );
                        }
                        if let Some(split) = option.split.as_ref() {
                            if asset.hood_split.is_none() {
                                self.find("split hood does not open", generic.clone());
                            }
                            for under in split.under_solids.iter().flatten() {
                                if !self.solids.contains_key(&car_parts_db::bstring_hash(under)) {
                                    self.find(
                                        "split hood's underside not held",
                                        format!("{generic}: {under}"),
                                    );
                                }
                            }
                            if split.under_solids.iter().any(Option::is_none) {
                                self.find("split hood names no underside", generic.clone());
                            }
                        }
                        if asset.hood_open.is_none() {
                            self.find("hood does not open", generic.clone());
                        }
                    }
                    _ => {}
                }
            }
        }
        // The carbon conversions, on the stock car and on each wide body.
        world.count("carbon conversions", 2);
        for (what, kit, trunk) in [("carbon kit", true, false), ("carbon trunk", false, true)] {
            self.source.set_carbon(kit, trunk);
            if let Some((_, new)) = self.build(what, &Fitted::default(), &stock) {
                if new.signature == stock.signature {
                    self.find("identical to stock", what.to_string());
                }
            }
        }
        self.source.set_carbon(false, false);
        // The performance looks.
        for (engine, brake) in [(2u8, 0u8), (3, 0), (0, 1), (0, 2), (0, 3)] {
            let what = format!("looks engine {engine} brake {brake}");
            world.count("performance looks", 1);
            self.source.set_looks(engine, brake);
            if let Some((asset, new)) = self.build(&what, &Fitted::default(), &stock) {
                if new.signature == stock.signature {
                    self.find("identical to stock", what.clone());
                }
                if asset.engine_model.is_empty() {
                    self.find("no engine", what.clone());
                }
                if engine == 3 && asset.effect_seats.engine_neon.is_empty() {
                    self.find("neon tubes missing", format!("{what}: engine"));
                }
                if asset.brake_model.is_empty() || asset.rear_brake_model.is_empty() {
                    self.find("no brake", what);
                }
            }
        }
        self.source.set_looks(0, 0);
    }

    /// Whether a slot's part sits where it should: in the car's box grown a
    /// quarter metre, its middle within 0.6 m of the stock part's.
    fn placed(
        &self,
        slot: BodySlot,
        option: &car_body::BodyOption,
        asset: &PlayerCarAsset,
        what: &str,
    ) {
        let Some((low, high)) = asset.slot_boxes[slot.index()] else {
            if option.level > 0 {
                self.find("the slot draws nothing", what.to_string());
            }
            return;
        };
        let reach = 0.45;
        if (0..3).any(|axis| {
            low[axis] < self.bounds.0[axis] - reach || high[axis] > self.bounds.1[axis] + reach
        }) {
            self.find(
                "reaches out of the car",
                format!("{what}: {low:.2?} to {high:.2?}"),
            );
        }
        if let Some((stock_low, stock_high)) = self.stock_boxes[slot.index()] {
            let apart = (0..3)
                .map(|axis| {
                    ((low[axis] + high[axis]) - (stock_low[axis] + stock_high[axis])).abs() / 2.0
                })
                .fold(0.0f32, f32::max);
            if apart > 0.5 {
                self.find("far from the stock part", format!("{what}: {apart:.2} m"));
            }
        }
    }

    /// Each shop row whose A solid carries a header matrix that would move
    /// it, with its box as the file has it (as it is drawn) and as that
    /// matrix places it (as the port drew it until 2026-12-26). An exhaust
    /// has its own seats and a spoiler its marker, so neither is asked.
    fn moved(&mut self) {
        let Some(parts) = std::fs::read(format!("nfsu2/CARS/{}/GEOMETRY.BIN", self.name))
            .ok()
            .and_then(|bytes| {
                let parts = gizmo_nfs::parse_geometry(&bytes).ok()?;
                let headers = car_markers::solid_headers(&bytes);
                let names: Vec<&str> = parts.iter().map(|part| part.name.as_str()).collect();
                let hashes = car_body::part_hashes(&names, &headers);
                Some(hashes.into_iter().zip(parts).collect::<HashMap<_, _>>())
            })
        else {
            return;
        };
        for slot in BodySlot::ALL {
            if matches!(slot, BodySlot::ExhaustTip | BodySlot::Spoiler) {
                continue;
            }
            for option in self.source.catalogue.options(slot).to_vec() {
                if option.folder.is_some() {
                    continue;
                }
                for lods in &option.pieces {
                    let Some(part) = parts.get(&lods[0]) else {
                        continue;
                    };
                    let [raw, placed] = boxes(part);
                    let apart = (0..3)
                        .flat_map(|axis| {
                            [
                                (raw.0[axis] - placed.0[axis]).abs(),
                                (raw.1[axis] - placed.1[axis]).abs(),
                            ]
                        })
                        .fold(0.0f32, f32::max);
                    if apart > 0.01 {
                        self.find(
                            "a shop row the header's matrix moved",
                            format!(
                                "{} {} level {} {}: drawn {:.2?} {:.2?}, was {:.2?} {:.2?}",
                                slot.log(),
                                option.label,
                                option.level,
                                option.solid.as_deref().unwrap_or("-"),
                                raw.0,
                                raw.1,
                                placed.0,
                                placed.1
                            ),
                        );
                    }
                }
            }
        }
    }

    fn specialties(&mut self) {
        let world = self.world;
        let stock = self.stock_read();
        let mut catalogue = car_specialties::Catalogue::build(&world.db);
        catalogue.set_car(&self.name);
        use car_specialties::Row;
        let tints = catalogue.parts(Row::WindowTint).to_vec();
        world.count("window tints", tints.len());
        for tint in &tints {
            let what = format!("tint {}", tint.name);
            match tint.material() {
                Some(material) if world.materials.contains(&material) => {
                    self.source.set_window_tint(Some(material));
                    if let Some((_, new)) = self.build(&what, &Fitted::default(), &stock) {
                        if tint.level > 0 && new.signature == stock.signature {
                            self.find("identical to stock", what);
                        }
                    }
                }
                material => self.find("material not in the table", format!("{what} {material:?}")),
            }
        }
        self.source.set_window_tint(None);
        // The doors: each style's animation, on the stock body and the kits.
        let doors = catalogue.parts(Row::Doors).to_vec();
        world.count("door styles", doors.len());
        let kits = self
            .source
            .catalogue
            .options(BodySlot::Widebody)
            .len()
            .max(1);
        for kit in 0..kits {
            let mut body = Fitted::default();
            body.choice[BodySlot::Widebody.index()] = kit;
            let Ok(asset) = self.source.build(&body) else {
                continue;
            };
            let number = self.source.catalogue.widebody_number(&body);
            for part in &doors {
                let style = car_openings::door_style(part.anim_style(), number);
                for (door, side) in asset.door_styles.iter().zip(["left", "right"]) {
                    if door
                        .get(usize::from(style))
                        .is_none_or(|open| open.is_none())
                    {
                        self.find(
                            "door style does not open",
                            format!("{} {side}, wide {number:?}", part.name),
                        );
                    }
                }
            }
            let faces = |solid: &str| {
                self.solids
                    .get(&car_parts_db::bstring_hash(&format!(
                        "{}_{solid}",
                        self.name
                    )))
                    .map_or(0, |(_, faces)| *faces)
            };
            if asset.opening_models[0].len() < faces("KIT00_TRUNK_A") + faces("KIT00_TRUNK_UNDER_A")
            {
                self.find("a trunk without its underside", format!("wide {number:?}"));
            }
            if asset.opening_opens[0].is_none() {
                self.find("trunk does not open", format!("wide {number:?}"));
            }
        }
        // The trunk audio.
        let layouts = catalogue.parts(Row::TrunkAudio).to_vec();
        world.count("trunk layouts", layouts.len());
        let audio = &world.folders["AUDIO"];
        for layout in layouts.iter().filter(|layout| layout.level > 0) {
            let positions = car_trunk_audio::positions(self.model, layout.level);
            let group = car_trunk_audio::component_group(layout.level);
            let none = player_car::TrunkAudioFit {
                layout: layout.hash,
                components: [None; 12],
            };
            self.source.set_trunk_audio(Some(none.clone()));
            let what = format!("audio layout {} L{}", layout.name, layout.level);
            let Some((asset, bare)) = self.build(&what, &Fitted::default(), &stock) else {
                continue;
            };
            if bare.signature == stock.signature {
                self.find("identical to stock", what.clone());
            }
            if layout.level == car_trunk_audio::CUSTOM && asset.effect_seats.trunk_neon.is_empty() {
                self.find("neon tubes missing", format!("{what}: trunk"));
            }
            // Its positions' markers.
            for &position in &positions {
                let empty = car_trunk_audio::empty_mesh(position, group);
                if !audio.contains_key(&car_parts_db::bstring_hash(empty)) {
                    self.find("solid not in the geometry", format!("{what}: {empty}"));
                }
            }
            let most = positions
                .iter()
                .map(|&position| catalogue.parts(Row::TrunkSlot(position as u8)).len())
                .max()
                .unwrap_or(0);
            for index in 0..most {
                let mut fit = none.clone();
                let mut names = Vec::new();
                for &position in &positions {
                    let parts = catalogue.parts(Row::TrunkSlot(position as u8));
                    let Some(part) = parts.get(index) else {
                        continue;
                    };
                    fit.components[position] = Some(part.hash);
                    let solid = world
                        .db
                        .find(part.hash)
                        .and_then(|part| world.db.lod_name(part, "AUDIO", group == 1, 0));
                    match solid {
                        Some(solid) if !audio.contains_key(&car_parts_db::bstring_hash(&solid)) => {
                            self.find(
                                "solid not in the geometry",
                                format!("audio {} L{}: {solid}", part.name, part.level),
                            );
                        }
                        None if part.level > 0 => self.find(
                            "solid not in the geometry",
                            format!("audio {} L{} names none", part.name, part.level),
                        ),
                        _ => {}
                    }
                    if position < 6 {
                        names.push(part.name.clone());
                    }
                }
                world.count("trunk components", positions.len());
                self.source.set_trunk_audio(Some(fit));
                let fitted = format!("{what} with {index}: {}", names.join(", "));
                if let Some((asset, new)) = self.build(&fitted, &Fitted::default(), &bare) {
                    if new.signature == bare.signature && index > 0 {
                        self.find("identical to stock", fitted.clone());
                    }
                    if asset.audio_models[1].is_empty() {
                        self.find("the slot draws nothing", fitted);
                    }
                }
            }
        }
        self.source.set_trunk_audio(None);
        // Neon: every colour has light in it.
        for row in [Row::Neon, Row::EngineNeon, Row::TrunkNeon] {
            world.count("neon", catalogue.parts(row).len());
            for part in catalogue.parts(row) {
                if part.level > 0 && part.neon().is_none() {
                    self.find("neon of no colour", part.name.clone());
                }
            }
        }
    }

    /// Each paint's material, and each component's paint on every shared
    /// part that takes one.
    fn paint(&mut self) {
        let world = self.world;
        use car_paint::Area;
        for area in Area::ALL {
            if matches!(area, Area::Rim | Area::Spinner) {
                continue;
            }
            for &brand in area.brands() {
                world.count(
                    &format!("paints {}", area.label()),
                    world.paints.of_brand(brand).len(),
                );
                for paint in world.paints.of_brand(brand) {
                    if !world.materials.contains(&paint.material) {
                        self.find(
                            "material not in the table",
                            format!("paint {} {:08X}", paint.name, paint.material),
                        );
                    }
                }
            }
        }
        // A colour the stock paint is not.
        let own = self.source.stock_paint().map(|paint| paint.rgb);
        let loud = |area: Area| {
            area.brands()
                .iter()
                .flat_map(|&brand| world.paints.of_brand(brand))
                .filter(|paint| {
                    own.is_none_or(|own| (0..3).any(|k| paint.rgb[k].abs_diff(own[k]) > 40))
                })
                .max_by_key(|paint| {
                    let [r, g, b] = paint.rgb.map(i32::from);
                    (r - g).abs() + (g - b).abs() + (b - r).abs()
                })
                .cloned()
        };
        let mut jobs: Vec<(Area, Fitted, (u8, u8), String)> = vec![
            (Area::Engine, Fitted::default(), (3, 0), "engine 3".into()),
            (Area::Brake, Fitted::default(), (0, 1), "brake 1".into()),
            (Area::Brake, Fitted::default(), (0, 2), "brake 2".into()),
            (Area::Brake, Fitted::default(), (0, 3), "brake 3".into()),
        ];
        for (area, slot) in [
            (Area::Spoiler, BodySlot::Spoiler),
            (Area::Roof, BodySlot::RoofScoop),
            (Area::Mirror, BodySlot::SideMirrors),
            (Area::Exhaust, BodySlot::ExhaustTip),
        ] {
            for (index, option) in self.source.catalogue.options(slot).iter().enumerate() {
                if option.level > 0 && !option.carbon && !option.unpaintable {
                    let mut body = Fitted::default();
                    body.choice[slot.index()] = index;
                    jobs.push((
                        area,
                        body,
                        (0, 0),
                        format!(
                            "{} {} L{} {}",
                            slot.log(),
                            option.label,
                            option.level,
                            option.solid.as_deref().unwrap_or("-")
                        ),
                    ));
                }
            }
        }
        let shown = |asset: &PlayerCarAsset| -> Vec<(u32, u16, u64)> {
            // Each skin face's colours and each face's shader.
            let mut out = Vec::new();
            for (model, triangles) in models(asset) {
                for triangle in triangles {
                    let mut colour = 0u64;
                    if let Some(texture) =
                        triangle.texture.and_then(|slot| asset.textures.get(slot))
                    {
                        for corner in 0..4 {
                            let uv: [f32; 2] = if corner == 3 {
                                std::array::from_fn(|k| {
                                    (triangle.uv[0][k] + triangle.uv[1][k] + triangle.uv[2][k])
                                        / 3.0
                                })
                            } else {
                                triangle.uv[corner]
                            };
                            let texel = |value: f32, size: u32| {
                                ((value.rem_euclid(1.0) * size as f32) as usize)
                                    .min(size as usize - 1)
                            };
                            let at = (texel(uv[1], texture.height) * texture.width as usize
                                + texel(uv[0], texture.width))
                                * 4;
                            if let Some(rgba) = texture.rgba.get(at..at + 4) {
                                for &byte in rgba {
                                    mix(&mut colour, u64::from(byte));
                                }
                            }
                        }
                    }
                    out.push((car_materials::bstring_hash(model), triangle.shader, colour));
                }
            }
            out
        };
        for (area, body, looks, what) in jobs {
            let Some(paint) = loud(area) else {
                continue;
            };
            world.count(&format!("painted parts {}", area.label()), 1);
            self.source.set_looks(looks.0, looks.1);
            self.source.set_component_paint(area, None);
            let plain = self.source.build(&body);
            self.source.set_component_paint(area, Some(&paint));
            let painted = self.source.build(&body);
            self.source.set_component_paint(area, None);
            let (Ok(plain), Ok(painted)) = (plain, painted) else {
                continue;
            };
            let (plain, painted) = (shown(&plain), shown(&painted));
            let changed = plain.iter().zip(&painted).filter(|(a, b)| a != b).count();
            let coloured = plain
                .iter()
                .zip(&painted)
                .filter(|(a, b)| a.2 != b.2)
                .count();
            if changed == 0 || coloured == 0 {
                self.find(
                    "a paint that changes nothing",
                    format!("{what}: {changed} faces, {coloured} in colour"),
                );
            }
        }
        self.source.set_looks(0, 0);
    }

    /// Every vinyl of the catalogue on the car's skin: whether its pack
    /// holds it, and whether it changes a texel a face of the car shows.
    fn vinyls(&mut self) {
        let world = self.world;
        let Ok(asset) = self.source.build(&Fitted::default()) else {
            return;
        };
        let size = car_vinyls::SKIN_SIZE;
        let mut covered = vec![false; size * size];
        for (_, triangles) in models(&asset) {
            for triangle in triangles.iter().filter(|triangle| {
                triangle
                    .texture
                    .is_some_and(|slot| asset.textures[slot].hash.0 == car_materials::SKIN_MAIN)
            }) {
                cover(&mut covered, size, &triangle.uv);
            }
        }
        let (catalogue, base) = self.source.vinyls();
        let (catalogue, base) = (catalogue.clone(), base.to_string());
        let path = format!("nfsu2/CARS/{}/VINYLS.BIN", self.name);
        let Some(mut pack) = car_vinyls::PackFile::open(std::path::Path::new(&path)) else {
            self.find("no vinyl pack", path);
            return;
        };
        let bare = car_vinyls::compose([200, 200, 200, 128], &[None; 7], &[]);
        for (category, _, _) in car_vinyls::CATEGORIES {
            for vinyl in catalogue
                .vinyls
                .iter()
                .filter(|vinyl| vinyl.category == category)
            {
                let what = format!(
                    "vinyl {} {} category {category} L{}",
                    vinyl.name, vinyl.texture, vinyl.level
                );
                world.count("vinyls", 1);
                if pack.entry(vinyl.texture_hash(&base)).is_none()
                    || pack.entry(vinyl.mask_hash(&base)).is_none()
                {
                    self.find("the car's pack lacks the vinyl (not listed)", what);
                    continue;
                }
                let (Some(texture), Some(mask)) = (
                    pack.texture(vinyl.texture_hash(&base)),
                    pack.texture(vinyl.mask_hash(&base)),
                ) else {
                    self.find("the vinyl does not decode", what);
                    continue;
                };
                let skin = car_vinyls::compose(
                    [200, 200, 200, 128],
                    &[None; 7],
                    &[car_vinyls::Layer {
                        vinyl: &texture,
                        mask: &mask,
                        remap: vinyl.remap.then_some([
                            Some([255, 0, 0, 255]),
                            Some([0, 255, 0, 255]),
                            Some([0, 0, 255, 255]),
                        ]),
                    }],
                );
                let changed = skin.iter().zip(&bare).filter(|(a, b)| a != b).count();
                let shown = skin
                    .iter()
                    .zip(&bare)
                    .zip(&covered)
                    .filter(|((a, b), &covered)| a != b && covered)
                    .count();
                if changed == 0 {
                    self.find("the vinyl changes nothing", what);
                } else if shown < 40 {
                    self.find(
                        "the vinyl shows nowhere on the stock body",
                        format!("{what}: {shown} texels"),
                    );
                }
            }
        }
        for vinyl in catalogue
            .vinyls
            .iter()
            .filter(|vinyl| !car_vinyls::CATEGORIES.iter().any(|c| c.0 == vinyl.category))
        {
            self.find(
                "a vinyl of no category",
                format!("{} {}", vinyl.name, vinyl.texture),
            );
        }
    }

    /// Every layout of every zone, on the stock body and each kit, with a
    /// decal at each position.
    fn decals(&mut self) {
        let world = self.world;
        let decals: Vec<car_decals::Decal> = self.source.decal_catalogue().decals.clone();
        let layouts = self.source.decal_layouts().clone();
        let kits = self
            .source
            .catalogue
            .options(BodySlot::Widebody)
            .len()
            .max(1);
        for kit in 0..kits {
            let mut body = Fitted::default();
            body.choice[BodySlot::Widebody.index()] = kit;
            let Ok(mut plain) = self.source.build(&body) else {
                continue;
            };
            let plain = read(world, &mut plain);
            let number = self.source.catalogue.widebody_number(&body);
            for zone in 0..car_decals::ZONES {
                let wide = number.is_some()
                    && (car_decals::LEFT_DOOR..=car_decals::RIGHT_QUARTER).contains(&zone);
                let mut offered: Vec<car_decals::Layout> = layouts
                    .of_zone(zone, wide)
                    .into_iter()
                    .filter(|layout| !wide || layout.wide == number)
                    .cloned()
                    .collect();
                if offered.is_empty() {
                    self.find("no decal layout", format!("zone {zone} wide {number:?}"));
                }
                offered.truncate(4);
                for layout in offered {
                    let what = format!("decals zone {zone} wide {number:?} {:08X}", layout.shape);
                    let solid = layout
                        .lods
                        .iter()
                        .find_map(|hash| self.solids.get(hash))
                        .map(|(name, _)| name.clone());
                    let Some(solid) = solid else {
                        self.find("solid not in the geometry", what);
                        continue;
                    };
                    let what = format!(
                        "{what} {}",
                        solid.replace(&format!("{}_", self.name), "<CAR>_")
                    );
                    if kit == 0 {
                        for decal in &decals {
                            match decal.texture(layout.shape) {
                                Some(hash) if world.decal_textures.contains_key(&hash) => {
                                    if !world.decal_textures[&hash] {
                                        self.find(
                                            "every texel clear",
                                            format!(
                                                "decal {} shape {:08X}",
                                                decal.name, layout.shape
                                            ),
                                        );
                                    }
                                }
                                hash => self.find(
                                    "decal texture in no pack",
                                    format!(
                                        "{} {} shape {:08X}: {hash:08X?}",
                                        decal.name,
                                        if decal.white() { "white" } else { "colour" },
                                        layout.shape
                                    ),
                                ),
                            }
                        }
                    }
                    let mut zones = [None; car_decals::ZONES];
                    zones[zone] = Some(layout.hash);
                    let mut fitted = [None; car_decals::ZONES * car_decals::POSITIONS];
                    for position in 0..layout.positions.min(car_decals::POSITIONS) {
                        fitted[zone * car_decals::POSITIONS + position] =
                            decals.get(position).map(|decal| decal.hash);
                    }
                    world.count("decal positions", layout.positions);
                    self.source.set_decals(zones, fitted);
                    let Some((_, new)) = self.build(&what, &body, &plain) else {
                        continue;
                    };
                    for position in 0..layout.positions {
                        let dummy = car_decals::dummy(position);
                        let faces: usize = new
                            .runs
                            .iter()
                            .filter(|(key, _)| key.named == dummy)
                            .map(|(_, run)| run.faces)
                            .sum();
                        if faces == 0 {
                            self.find(
                                if self.runs_of(&layout.lods).contains(&dummy) {
                                    "the slot draws nothing"
                                } else {
                                    "the file's layout has no face for the position"
                                },
                                format!("{what} position {position}"),
                            );
                        }
                    }
                    self.source.set_decals(
                        [None; car_decals::ZONES],
                        [None; car_decals::ZONES * car_decals::POSITIONS],
                    );
                }
            }
        }
    }

    /// A racer dressed by `kind`, built with its levels.
    fn racer(&mut self, kind: &str, config: &racer_dress::Config) {
        let world = self.world;
        let Some(dresser) =
            racer_dress::Dresser::new(&world.db, &world.owners, &world.globalb, self.model)
        else {
            return;
        };
        world.count(&format!("racers {kind}"), 1);
        let look = dresser.look(config);
        let (body, missing) = look.fitted(&self.source.catalogue);
        if missing > 0 {
            for &(slot, hash, level) in &look.body {
                if level > 0
                    && !self
                        .source
                        .catalogue
                        .options(slot)
                        .iter()
                        .any(|option| option.hash == hash)
                {
                    let name = world.db.find(hash).map_or("?", |part| world.db.name(part));
                    self.find(
                        "a racer's part not an option",
                        format!("{kind} {} {name}", slot.log()),
                    );
                }
            }
        }
        let part = |slot: u16| {
            look.custom
                .iter()
                .find(|(each, _)| *each == slot)
                .map(|(_, hash)| *hash)
        };
        // As `prepare_player_car`.
        let paint = part(car_paint::Area::Base.car_slot());
        if let Some(hash) = paint.filter(|&hash| world.paints.find(hash).is_none()) {
            self.find("a racer's paint not found", format!("{kind} {hash:08X}"));
        }
        self.source
            .set_paint(paint.and_then(|hash| world.paints.find(hash)));
        self.source.set_rim(part(car_rims::CAR_SLOT_FRONT));
        if part(car_rims::CAR_SLOT_FRONT).is_some() && self.source.rim().is_none() {
            let level = part(car_rims::CAR_SLOT_FRONT)
                .and_then(|hash| world.db.find(hash))
                .map_or(0, |part| part.level());
            if level > 0 {
                self.find("a racer's rim not found", kind.to_string());
            }
        }
        let vinyls = car_vinyls::layers_of(&part);
        for (hash, _) in &vinyls {
            let vinyl = self.source.vinyls().0.find(*hash).cloned();
            match vinyl {
                Some(vinyl) if self.source.has_vinyl(&vinyl) => {}
                Some(vinyl) => self.find(
                    "the car's pack lacks a racer's vinyl",
                    format!("{kind} {} category {}", vinyl.texture, vinyl.category),
                ),
                None => {
                    if world.db.find(*hash).is_none_or(|part| part.level() > 0) {
                        self.find("a racer's vinyl not found", format!("{kind} {hash:08X}"))
                    }
                }
            }
        }
        self.source.set_vinyls(&vinyls);
        let components = car_paint::components(&part);
        for (index, hash) in components.iter().enumerate() {
            let area = car_paint::Area::ALL[index];
            let found = hash.and_then(|hash| world.paints.find(hash));
            if let (Some(hash), None) = (hash, found) {
                self.find(
                    "a racer's paint not found",
                    format!("{kind} {} {hash:08X}", area.label()),
                );
            }
            self.source.set_component_paint(area, found);
        }
        let decals = car_decals::setup(&part);
        self.source.set_decals(decals.0, decals.1);
        let (kit, trunk) = car_carbon::conversions(&look.custom);
        self.source.set_carbon(kit, trunk);
        let stock = self.stock_read();
        let Some((asset, _)) = self.build(kind, &body, &stock) else {
            return;
        };
        for (level, name) in asset.levels.iter().zip(["B", "C", "D"]) {
            if level.body_model.is_empty() {
                self.find("a racer's level draws nothing", format!("{kind} {name}"));
            }
            if asset.decal_model.len()
                + asset
                    .opening_decal_models
                    .iter()
                    .map(Vec::len)
                    .sum::<usize>()
                > 0
                && level.decal_model.is_empty()
            {
                self.find("a racer's level has no decals", format!("{kind} {name}"));
            }
        }
        for (index, hash) in decals.1.iter().enumerate() {
            let Some(hash) = hash else { continue };
            if world.db.find(*hash).is_none_or(|part| part.level() == 0) {
                continue;
            }
            let position = index % car_decals::POSITIONS;
            let drawn = [&asset.decal_model]
                .into_iter()
                .chain(asset.opening_decal_models.iter())
                .flatten()
                .any(|triangle| triangle.texture_hash == car_decals::dummy(position));
            if !drawn {
                self.find(
                    "a racer's decal draws nothing",
                    format!("{kind} zone {} position {position}", index / 8),
                );
            }
        }
    }
}

/// A solid's box as stored, and as `should_place` reads its matrix.
fn boxes(part: &gizmo_nfs::NfsMeshPart) -> [([f32; 3], [f32; 3]); 2] {
    let centroid = gizmo_nfs::placement::part_centroid(part);
    let apply = gizmo_nfs::placement::should_place(&part.transform, &centroid);
    [false, apply].map(|apply| {
        let mut low = [f32::MAX; 3];
        let mut high = [f32::MIN; 3];
        for point in &part.positions {
            let point = gizmo_nfs::placement::place_point(&part.transform, *point, apply);
            for axis in 0..3 {
                low[axis] = low[axis].min(point[axis]);
                high[axis] = high[axis].max(point[axis]);
            }
        }
        (low, high)
    })
}

/// The car's solids whose matrix is not the identity, by [`boxes`].
fn matrices(world: &World, car: &str) {
    let Ok(parts) = std::fs::read(format!("nfsu2/CARS/{car}/GEOMETRY.BIN"))
        .map_err(|_| ())
        .and_then(|bytes| gizmo_nfs::parse_geometry(&bytes).map_err(|_| ()))
    else {
        return;
    };
    for part in &parts {
        let m = &part.transform;
        let identity =
            (0..4).all(|r| (0..4).all(|c| (m[r][c] - f32::from(u8::from(r == c))).abs() < 1.0e-3));
        if identity || part.positions.is_empty() {
            continue;
        }
        let centroid = gizmo_nfs::placement::part_centroid(part);
        let [raw, placed] = boxes(part);
        world.find(
            if gizmo_nfs::placement::should_place(m, &centroid) {
                "matrix applied"
            } else {
                "matrix left"
            },
            format!(
                "{car} {} det {:.2} t {:.2?} raw {:.2?} {:.2?} placed {:.2?} {:.2?}",
                part.name,
                gizmo_nfs::placement::det3(m),
                &m[3][..3],
                raw.0,
                raw.1,
                placed.0,
                placed.1
            ),
            car,
        );
    }
}

/// The traffic (records of type 2): each model's solids by level, its skins,
/// and each run's texture in `CARS/TEXTURES.BIN` or a global pack.
fn traffic(world: &World) {
    let Some(base) = car_suspension::car_table_base(&world.globalb) else {
        return;
    };
    for index in 0..64 {
        let record = base + index * car_suspension::RECORD_STRIDE;
        let Some(name) = world.globalb.get(record..record + 0x10) else {
            break;
        };
        let name = String::from_utf8_lossy(name.split(|&byte| byte == 0).next().unwrap_or(&[]))
            .into_owned();
        if world.globalb.get(record + 0x844..record + 0x848) != Some(&2u32.to_le_bytes()[..]) {
            continue;
        }
        let Ok(bytes) = std::fs::read(format!("nfsu2/CARS/{name}/GEOMETRY.BIN")) else {
            world.find("no geometry", "traffic".to_string(), &name);
            continue;
        };
        world.count("traffic models", 1);
        let parts = gizmo_nfs::parse_geometry(&bytes).unwrap_or_default();
        let mut stood = None;
        for suffix in ["BODY_A", "BODY_B", "BODY_C", "TIRE_FRONT_A", "TIRE_FRONT_B"] {
            let wanted = format!("{name}_{suffix}");
            let Some(part) = parts.iter().find(|part| part.name == wanted) else {
                world.find(
                    "solid not in the geometry",
                    format!("traffic {suffix}"),
                    &name,
                );
                continue;
            };
            if suffix.starts_with("BODY") {
                let (low, high) = *stood.get_or_insert((part.bbox_min, part.bbox_max));
                if (0..3).any(|axis| {
                    part.bbox_min[axis] < low[axis] - 0.35
                        || part.bbox_max[axis] > high[axis] + 0.35
                }) || high[0] - low[0] < 1.3 * (high[1] - low[1])
                    || low[2] < -0.5
                {
                    world.find(
                        "a traffic body out of place",
                        format!("{suffix} {:.2?} to {:.2?}", part.bbox_min, part.bbox_max),
                        &name,
                    );
                }
            }
            for run in &part.materials {
                let hash = run.hash.0;
                if !world.decal_textures.contains_key(&hash) && world.global(hash).is_none() {
                    world.find(
                        "texture in no pack",
                        format!(
                            "{hash:08X} in traffic {suffix}, shader {:08X}",
                            run.shader.0
                        ),
                        &name,
                    );
                }
            }
        }
        let count = usize::from(world.globalb[record + 0xD9].max(1));
        for k in 0..count {
            let skin = format!("{name}_SKIN{}", world.globalb[record + 0x880 + k]);
            world.count("traffic skins", 1);
            if !world
                .decal_textures
                .contains_key(&car_parts_db::bstring_hash(&skin))
            {
                world.find("texture in no pack", format!("skin {skin}"), &name);
            }
        }
    }
}

/// `--solids`.
fn list_solids(text: &str, folders: &[String]) {
    let hash = u32::from_str_radix(text, 16)
        .ok()
        .filter(|_| text.len() == 8);
    for folder in folders {
        let Ok(bytes) = std::fs::read(format!("nfsu2/CARS/{folder}/GEOMETRY.BIN")) else {
            continue;
        };
        let Ok(parts) = gizmo_nfs::parse_geometry(&bytes) else {
            continue;
        };
        for part in parts.iter().filter(|part| match hash {
            Some(hash) => part
                .materials
                .iter()
                .any(|run| run.hash.0 == hash || run.shader.0 == hash),
            None => part.name.contains(text),
        }) {
            println!(
                "{folder} {} {} faces {:.2?} to {:.2?}",
                part.name,
                part.triangle_count(),
                part.bbox_min,
                part.bbox_max
            );
            for run in &part.materials {
                println!(
                    "    texture {:08X} shader {:08X} faces {}",
                    run.hash.0,
                    run.shader.0,
                    run.index_count / 3
                );
            }
        }
    }
}

/// Marks the texels a triangle's coordinates cover.
fn cover(covered: &mut [bool], size: usize, uv: &[[f32; 2]; 3]) {
    let point = |k: usize| [uv[k][0] * size as f32, uv[k][1] * size as f32];
    let [a, b, c] = [point(0), point(1), point(2)];
    let low = [
        a[0].min(b[0]).min(c[0]).floor(),
        a[1].min(b[1]).min(c[1]).floor(),
    ];
    let high = [
        a[0].max(b[0]).max(c[0]).ceil(),
        a[1].max(b[1]).max(c[1]).ceil(),
    ];
    if high[0] - low[0] > 2048.0 || high[1] - low[1] > 2048.0 {
        return;
    }
    let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    if area.abs() < 1.0e-6 {
        return;
    }
    let mut y = low[1];
    while y <= high[1] {
        let mut x = low[0];
        while x <= high[0] {
            let p = [x + 0.5, y + 0.5];
            let edge = |u: [f32; 2], v: [f32; 2]| {
                ((v[0] - u[0]) * (p[1] - u[1]) - (v[1] - u[1]) * (p[0] - u[0])) / area
            };
            if edge(a, b) >= 0.0 && edge(b, c) >= 0.0 && edge(c, a) >= 0.0 {
                let wrap = |value: f32| (value as i64).rem_euclid(size as i64) as usize;
                covered[wrap(y) * size + wrap(x)] = true;
            }
            x += 1.0;
        }
        y += 1.0;
    }
}

/// `GLOBALB.BUN`'s 32 car presets (`0x30220`): name, model and parts.
fn presets(globalb: &[u8]) -> Vec<(String, String, Vec<u32>)> {
    let Some((body, size)) = ai_opponent_car::find_container(globalb, 0x0003_0220) else {
        return Vec::new();
    };
    let text = |bytes: &[u8]| {
        let stop = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
        String::from_utf8_lossy(&bytes[..stop]).into_owned()
    };
    globalb[body..body + size]
        .chunks_exact(0x338)
        .map(|r| {
            (
                text(&r[0x28..0x48]),
                text(&r[0x08..0x28]),
                (0..170)
                    .map(|k| u32::from_le_bytes(r[0x4C + 4 * k..0x50 + 4 * k].try_into().unwrap()))
                    .collect(),
            )
        })
        .collect()
}

fn containers(bytes: &[u8]) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(header) = bytes.get(at..at + 8) {
        let id = u32::from_le_bytes(header[..4].try_into().unwrap());
        let size = u32::from_le_bytes(header[4..].try_into().unwrap()) as usize;
        let Some(block) = bytes.get(at..at + 8 + size) else {
            break;
        };
        if id == 0xB330_0000 {
            out.push(block.to_vec());
        }
        at += 8 + size;
    }
    out
}

fn world() -> World {
    let raw = std::fs::read("nfsu2/GLOBAL/GLOBALB.BUN").expect("GLOBALB.BUN");
    let globalb = gizmo_nfs::compression::decompress(&raw).expect("GLOBALB.BUN");
    let packs = ["GLOBALB.BUN", "InGameCommon.bun", "GlobalTexturesNA.bin"]
        .iter()
        .flat_map(|name| {
            containers(&std::fs::read(format!("nfsu2/GLOBAL/{name}")).unwrap_or_default())
        })
        .collect();
    let folders = [
        "SPOILER",
        "SPOILER_HATCH",
        "SPOILER_SUV",
        "ROOF",
        "MIRRORS_POST",
        "MIRRORS_BODY",
        "MIRRORS_SUV",
        "MIRRORS_HUMMER",
        "EXHAUST",
        "AUDIO",
        "BRAKES",
    ]
    .iter()
    .map(|name| {
        let bytes = std::fs::read(format!("nfsu2/CARS/{name}/GEOMETRY.BIN")).unwrap_or_default();
        (name.to_string(), solids(&bytes))
    })
    .collect();
    let bytes = std::fs::read("nfsu2/CARS/TEXTURES.BIN").expect("CARS/TEXTURES.BIN");
    let decal_textures = gizmo_nfs::Tpk::directory(&bytes)
        .expect("CARS/TEXTURES.BIN")
        .iter()
        .filter_map(|entry| {
            let texture = gizmo_nfs::Tpk::decode_one(&bytes, entry).ok()?;
            Some((
                entry.hash.0,
                texture.rgba.chunks_exact(4).any(|texel| texel[3] > 0),
            ))
        })
        .collect();
    let db = car_parts_db::PartsDatabase::parse(&globalb).expect("the parts database");
    World {
        owners: car_parts_db::OwnerTable::parse(&globalb).expect("the owner table"),
        paints: car_paint::Catalogue::build(&db),
        materials: car_materials::parse_material_table(&globalb)
            .iter()
            .map(|material| material.hash)
            .collect(),
        db,
        packs,
        globals: Mutex::default(),
        folders,
        decal_textures,
        findings: Mutex::default(),
        rows: Mutex::default(),
        globalb,
    }
}

fn main() {
    let started = std::time::Instant::now();
    let mut racers = 12usize;
    let mut only: Option<Vec<String>> = None;
    let mut solids_of: Option<String> = None;
    let mut cars = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--racers" => racers = args.next().and_then(|n| n.parse().ok()).unwrap_or(racers),
            "--only" => {
                only = args
                    .next()
                    .map(|list| list.split(',').map(str::to_string).collect())
            }
            "--solids" => solids_of = args.next(),
            _ => cars.push(arg.to_ascii_uppercase()),
        }
    }
    if let Some(text) = solids_of {
        list_solids(&text, &cars);
        return;
    }
    let wants = |what: &str| {
        only.as_ref()
            .is_none_or(|only| only.iter().any(|each| each == what))
    };
    let world = world();
    let models: Vec<(u32, String)> = car_suspension::player_car_names(&world.globalb)
        .into_iter()
        .filter(|(_, name)| {
            std::path::Path::new(&format!("nfsu2/CARS/{name}/GEOMETRY.BIN")).is_file()
                && std::fs::metadata(format!("nfsu2/CARS/{name}/TEXTURES.BIN"))
                    .is_ok_and(|file| file.len() > 0)
                && (cars.is_empty() || cars.contains(name))
        })
        .collect();
    let presets = presets(&world.globalb);
    println!(
        "{} cars: {}",
        models.len(),
        models
            .iter()
            .map(|(_, name)| name.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    );
    // Each car's stages apart, a source of its own a job.
    let stages = [
        "body", "spec", "paint", "vinyl", "decal", "racer", "preset", "matrix", "moved",
    ];
    let jobs: Vec<(usize, &str)> = stages
        .iter()
        .filter(|stage| wants(stage))
        .flat_map(|&stage| (0..models.len()).map(move |car| (car, stage)))
        .collect();
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism()
        .map_or(8, |n| n.get())
        .min(20);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| loop {
                let Some(&(car, stage)) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) else {
                    return;
                };
                let (model, name) = &models[car];
                let model = *model as usize;
                let racer = matches!(stage, "racer" | "preset");
                let mine: Vec<&(String, String, Vec<u32>)> =
                    presets.iter().filter(|preset| preset.1 == *name).collect();
                if stage == "preset" && mine.is_empty() {
                    continue;
                }
                let Some(mut sweep) = Sweep::open(&world, model, name, racer) else {
                    world.find("does not read", stage.to_string(), name);
                    continue;
                };
                match stage {
                    "matrix" => matrices(&world, name),
                    "body" => sweep.body(),
                    "moved" => sweep.moved(),
                    "spec" => sweep.specialties(),
                    "paint" => sweep.paint(),
                    "vinyl" => sweep.vinyls(),
                    "decal" => sweep.decals(),
                    _ => {
                        let Some(dresser) = racer_dress::Dresser::new(
                            &world.db,
                            &world.owners,
                            &world.globalb,
                            model,
                        ) else {
                            continue;
                        };
                        if stage == "preset" {
                            for (preset, _, parts) in mine {
                                let config = dresser.dress(
                                    racer_dress::Kind::Preset(parts),
                                    &[0.0; 10],
                                    (0, 0),
                                    &mut |_| 0,
                                );
                                sweep.racer(&format!("preset {preset}"), &config);
                            }
                            continue;
                        }
                        for seed in 0..racers {
                            let levels = [(seed % 4) as f32; 10];
                            for (kind, label) in [
                                (racer_dress::Kind::Random, "random"),
                                (racer_dress::Kind::Ambient, "free roam"),
                            ] {
                                let mut rng = career::Rng(
                                    (seed as u32 * 31 + model as u32).wrapping_mul(0x9E37_79B9) | 1,
                                );
                                let config =
                                    dresser.dress(kind, &levels, (0, 0), &mut |n| rng.draw(n));
                                sweep.racer(label, &config);
                            }
                        }
                    }
                }
            });
        }
    });
    if wants("traffic") {
        traffic(&world);
    }
    println!("\nrows swept over all cars:");
    for (row, count) in world.rows.lock().unwrap().iter() {
        println!("  {row:40} {count}");
    }
    let findings = world.findings.lock().unwrap();
    let mut last = "";
    for ((class, what), cars) in findings.iter() {
        if class != last {
            println!("\n== {class}");
            last = class;
        }
        let list: Vec<&str> = cars.iter().map(String::as_str).collect();
        println!("  {what} [{}] {}", cars.len(), list.join(" "));
    }
    println!("\n{:.1} s", started.elapsed().as_secs_f32());
}
