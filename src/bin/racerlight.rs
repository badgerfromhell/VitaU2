//! What lighting a racer as the player's car costs (N41, item 160): each car
//! loaded stock as `load_opponent_car` loads it, its light meshes built as
//! `build_retained_car` builds them and kept to the parts a racer draws
//! (`CarLight::for_racer`), the heap they hold (`CarLight::size`), the heap
//! a pass's result holds on its way to the main thread, and the time one
//! pass of `car_light_job::light_car` takes on this host, three ways: no
//! reflection, the sky per vertex (Car Reflection without the cube), and
//! the opaque faces' reflection left to the per-pixel pass (the cube). The draw calls are the runlog's to count: `region_cook` splits a
//! car's batches by cell and band as well, which this does not.
//!
//! Host numbers: a desktop core is several times the Vita's Cortex-A9 at
//! 444 MHz, so the times say how the cars compare and what each way adds,
//! not what the device spends; the runlog's `opponent` cost line says that.
//! The sky here is a flat grey image of the runtime's size, standing in for
//! `SKY_NIGHT_A` only as a lookup's cost. The surfaces follow `car_surface`
//! but for the global textures' alpha (`GLOBALB.BUN`'s images count whole).
//!
//! A second table asks what R6's levels of detail give a racer: the car's
//! stock solids as a racer loads them (`car_body::select`), each one's
//! solid at B, C and D by the hash route (`car_lod`: `0x634800`'s table,
//! a missing level taking the level above's, and `0x623080`'s gate), and
//! the vertices at each level. A chosen solid no row names goes by its name
//! and is counted apart, beside the picks whose name the file clipped
//! before its level's letter, which the name route alone could not follow.
//!
//! A third, `--look`, asks how near the one colour a racer's level draws in
//! until its first light pass comes to that pass: each car in its stock
//! paint and [`PAINTS`] of the 150 body paints, from eight eyes all round
//! it, with the key lights alone and with a street lamp beside it. The faces
//! the eye sees, each by the area it shows, are lit as the pass lights them
//! (the harmonic at each vertex, the diffuse times the texture and the
//! specular over it by the skin's own gloss) and drawn in one colour, and
//! their mean luminance printed for the skin, for the body's other opaque
//! faces and for a wheel; and what the reflection adds to the skin under the
//! night sky alone, which one colour leaves out.
//!
//! A fourth, `--put`, asks what putting a pass into the car's buffers costs
//! the main thread, a store a slot and as runs ([`put_in`]).
//!
//! Usage: `racerlight [--levels | --look | --put] [CAR ...]` (every car with
//! a folder and a record, else; each option its table alone); run from the
//! folder holding `nfsu2/`.

#![allow(dead_code)]

#[path = "../car_body.rs"]
mod car_body;
#[allow(dead_code)]
#[path = "../car_carbon.rs"]
mod car_carbon;
#[allow(dead_code)]
#[path = "../car_damage.rs"]
mod car_damage;
#[path = "../car_decals.rs"]
mod car_decals;
#[path = "../car_envmap.rs"]
mod car_envmap;
#[path = "../car_hood.rs"]
mod car_hood;
#[path = "../car_hull.rs"]
mod car_hull;
#[path = "../car_light.rs"]
mod car_light;
#[path = "../car_light_job.rs"]
mod car_light_job;
#[path = "../car_lod.rs"]
mod car_lod;
#[path = "../car_markers.rs"]
mod car_markers;
#[path = "../car_materials.rs"]
mod car_materials;
#[path = "../car_openings.rs"]
#[allow(dead_code)]
mod car_openings;
#[path = "../car_paint.rs"]
mod car_paint;
#[path = "../car_parts_db.rs"]
mod car_parts_db;
#[path = "../car_rating.rs"]
mod car_rating;
#[path = "../car_rims.rs"]
mod car_rims;
#[path = "../car_suspension.rs"]
mod car_suspension;
#[path = "../car_trunk_audio.rs"]
#[allow(dead_code)]
mod car_trunk_audio;
#[path = "../car_vinyls.rs"]
mod car_vinyls;
#[path = "../geometry_pieces.rs"]
mod geometry_pieces;
#[path = "../language.rs"]
mod language;
#[path = "../player_car.rs"]
mod player_car;
#[path = "../racer_colour.rs"]
mod racer_colour;
#[path = "../shop_prices.rs"]
mod shop_prices;
#[path = "../sky.rs"]
mod sky;
#[path = "../world_anim.rs"]
mod world_anim;
#[path = "../world_texture_decode.rs"]
mod world_texture_decode;
#[path = "../world_tpk.rs"]
mod world_tpk;

use car_light::{Environment, Image, LightMode, LitMesh, LitVertex, Surface};
use car_light_job::{CarLight, CarLightJob, CarPart, CarPartLight};
use std::sync::Arc;
use std::time::Instant;

/// `main.rs`'s `SKY_REFLECTION_SIDE`.
const SKY_SIDE: usize = 256;

/// Passes timed per way, the best kept.
const PASSES: usize = 40;

/// `car_surface`, the texture's alpha from its texels.
fn surface(
    triangle: &player_car::CarTriangle,
    asset: &player_car::PlayerCarAsset,
) -> (Surface, car_materials::TextureAlpha) {
    let is_glass = triangle.surface == car_materials::SurfaceClass::Glass;
    let alpha = triangle
        .texture
        .and_then(|slot| asset.textures.get(slot))
        .map_or(car_materials::TextureAlpha::Whole, |texture| {
            car_materials::texture_alpha(texture.hash.0, &texture.rgba)
        });
    let base = if triangle.texture.is_some() {
        [255; 3]
    } else {
        triangle.base_color
    };
    (
        Surface {
            shader: asset
                .shaders
                .get(usize::from(triangle.shader))
                .copied()
                .unwrap_or(car_materials::MISSING_SHADER),
            base: base.map(|byte| f32::from(byte) / 255.0),
            texture_alpha: if is_glass {
                car_materials::WINDOW_TEXTURE_ALPHA
            } else if car_materials::skin_hashes(&asset.name).contains(&triangle.texture_hash) {
                car_materials::PAINT_GLOSS
            } else {
                1.0
            },
            translucent: is_glass,
            alpha_per_texel: alpha == car_materials::TextureAlpha::Gloss,
            envmap: triangle.envmap,
        },
        alpha,
    )
}

/// One part's light, as `build_lit_car_part` builds it: the textured faces
/// and the untextured apart, a batch a texture and pass (`region_cook`
/// splits them further by cell and band, which leaves the lit vertices as
/// they are).
fn part_light(
    kind: CarPart,
    triangles: &[player_car::CarTriangle],
    asset: &player_car::PlayerCarAsset,
    surfaces: &mut Vec<Surface>,
    mode: LightMode,
) -> CarPartLight {
    let mut keyed: Vec<(u8, Option<usize>, usize)> = Vec::new();
    let mut surface_of = Vec::with_capacity(triangles.len());
    for (index, triangle) in triangles.iter().enumerate() {
        let (surface, alpha) = surface(triangle, asset);
        let at = surfaces
            .iter()
            .position(|known| *known == surface)
            .unwrap_or_else(|| {
                surfaces.push(surface);
                surfaces.len() - 1
            });
        surface_of.push(at as u16);
        // The pass: glass blends, coverage is cut out, the rest opaque.
        let pass = if triangle.surface == car_materials::SurfaceClass::Glass {
            2
        } else if alpha == car_materials::TextureAlpha::Coverage {
            1
        } else {
            0
        };
        keyed.push((pass, triangle.texture, index));
    }
    keyed.sort_unstable_by_key(|&(pass, texture, index)| (texture.is_none(), pass, texture, index));
    let mut textured_batches = Vec::new();
    let mut textured = Vec::new();
    let mut colored = Vec::new();
    let mut batch = 0usize;
    for group in keyed.chunk_by(|a, b| (a.0, a.1) == (b.0, b.1)) {
        let corners = |&(_, _, index): &(u8, Option<usize>, usize)| {
            let triangle = &triangles[index];
            let surface = surface_of[index];
            (0..3).map(move |corner| LitVertex {
                position: triangle.p[corner],
                normal: triangle.n[corner],
                surface,
                mode,
            })
        };
        if group[0].1.is_some() {
            textured_batches.push((batch, textured.len(), 3 * group.len()));
            textured.extend(group.iter().flat_map(corners));
        } else {
            colored.extend(group.iter().flat_map(corners));
        }
        batch += 1;
    }
    let textured = LitMesh::build(textured);
    let pixel_env = vec![true; textured.vertices.len()];
    CarPartLight {
        part: kind,
        level: 0,
        colored: LitMesh::build(colored),
        textured,
        textured_batches,
        batch_count: batch,
        published: Vec::new(),
        published_lights: Vec::new(),
        published_speculars: Vec::new(),
        published_split: None,
        pixel_env,
        published_env: Vec::new(),
        glass_slots: Vec::new(),
    }
}

fn job(environment: Option<&Arc<Environment>>, per_pixel: bool, yaw: f32) -> CarLightJob {
    let camera = car_light::Frame {
        forward: [yaw.cos(), yaw.sin(), 0.0],
        left: [-yaw.sin(), yaw.cos(), 0.0],
        up: [0.0, 0.0, 1.0],
    };
    let car = car_light::Frame {
        forward: [1.0, 0.0, 0.0],
        left: [0.0, 1.0, 0.0],
        up: [0.0, 0.0, 1.0],
    };
    let axes = [car.forward, car.left, car.up];
    CarLightJob {
        harmonic: car_light::car_harmonic(&camera, &car, [0.0; 3], &[]),
        eye: [-6.0 * yaw.cos(), -6.0 * yaw.sin(), 2.0],
        glass: 1.0,
        specular: 1.0,
        split_specular: true,
        environment: environment.map(|environment| (Arc::clone(environment), axes, 1.0)),
        per_pixel,
        glass_damage: false,
        levels: car_light_job::level_bit(0),
        // No trunk audio: the probe times the body's light alone.
        audio: None,
    }
}

/// The best of [`PASSES`] passes, microseconds, each from a new eye so every
/// colour changes as it does while the racer moves; and the most bytes a
/// pass's result held on its way to the main thread.
fn time(
    light: &mut CarLight,
    environment: Option<&Arc<Environment>>,
    per_pixel: bool,
) -> (f64, usize) {
    let mut best = f64::MAX;
    let mut most = 0;
    for pass in 0..PASSES {
        let job = job(environment, per_pixel, pass as f32 * 0.37);
        let started = Instant::now();
        let colours = car_light_job::light_car(light, &job);
        let micros = started.elapsed().as_secs_f64() * 1e6;
        let bytes: usize = colours
            .iter()
            .map(|part| {
                part.changed.capacity() * 8
                    + part.tints.capacity() * 4
                    + part.lights.held()
                    + part.speculars.held()
                    + part.envmap.held()
            })
            .sum();
        most = most.max(bytes);
        std::hint::black_box(colours);
        best = best.min(micros);
    }
    (best, most)
}

/// What the main thread does with a pass's textured lists, two ways: a store
/// at each changed slot, as it did until 2026-12-26, and the runs
/// (`car_light_job::Runs`). The car drives past a street lamp every 30 m,
/// turning slowly, a pass every 1.2 m (53 km/h at the device's 13 passes a
/// second). Its slots, the mean slots changed a pass in each list, the
/// runs, the slots they copy, and both ways' microseconds a pass here, into
/// the host's cached memory (the device's is uncached, where a store alone
/// costs more yet).
fn put_in(name: &str, light: &mut CarLight, sky: &Arc<Environment>) {
    const DRIVE: usize = 400;
    let slots: usize = light.parts.iter().map(|p| p.textured.slots.len()).sum();
    let mut buffers: Vec<(Vec<u32>, Vec<u32>, Vec<[u32; 2]>)> = light
        .parts
        .iter()
        .map(|part| {
            let slots = part.textured.slots.len();
            (vec![0; slots], vec![0; slots], vec![[0; 2]; slots])
        })
        .collect();
    let mut stored = buffers.clone();
    let mut changed = [0usize; 3];
    let mut untextured = 0;
    let (mut runs, mut copied) = (0usize, 0usize);
    let (mut by_slot, mut by_run) = (0f64, 0f64);
    for pass in 0..DRIVE {
        let along = pass as f32 * 1.2;
        let yaw = 0.3 * (along * 0.01).sin();
        let frame = |yaw: f32| car_light::Frame {
            forward: [yaw.cos(), yaw.sin(), 0.0],
            left: [-yaw.sin(), yaw.cos(), 0.0],
            up: [0.0, 0.0, 1.0],
        };
        let lamps = [car_light::Lamp {
            position: [15.0 - along % 30.0, 5.0, 7.0],
            colour: [255, 204, 128],
            inner: 0.0,
            outer: 20.0,
        }];
        let job = CarLightJob {
            harmonic: car_light::car_harmonic(&frame(yaw * 0.8), &frame(yaw), [0.0; 3], &lamps),
            ..job(Some(sky), true, 0.1 * yaw)
        };
        let before: Vec<_> = light
            .parts
            .iter()
            .map(|part| {
                (
                    part.published_lights.clone(),
                    part.published_speculars.clone(),
                    part.published_env.clone(),
                )
            })
            .collect();
        let colours = car_light_job::light_car(light, &job);
        // The lists the runs took the place of.
        fn list<T: Copy + PartialEq>(before: &[T], now: &[T]) -> Vec<(u32, T)> {
            now.iter()
                .enumerate()
                .filter(|&(slot, value)| before.get(slot) != Some(value))
                .map(|(slot, &value)| (slot as u32, value))
                .collect()
        }
        let lists: Vec<_> = light
            .parts
            .iter()
            .zip(&before)
            .map(|(part, before)| {
                (
                    list(&before.0, &part.published_lights),
                    list(&before.1, &part.published_speculars),
                    list(&before.2, &part.published_env),
                )
            })
            .collect();
        let started = Instant::now();
        for (list, buffer) in lists.iter().zip(&mut stored) {
            for &(slot, value) in &list.0 {
                if let Some(at) = buffer.0.get_mut(slot as usize) {
                    *at = value;
                }
            }
            for &(slot, value) in &list.1 {
                if let Some(at) = buffer.1.get_mut(slot as usize) {
                    *at = value;
                }
            }
            for &(slot, value) in &list.2 {
                if let Some(at) = buffer.2.get_mut(slot as usize) {
                    *at = value;
                }
            }
        }
        let slot_us = started.elapsed().as_secs_f64() * 1e6;
        let started = Instant::now();
        for (part, buffer) in colours.iter().zip(&mut buffers) {
            part.lights.put(&mut buffer.0);
            part.speculars.put(&mut buffer.1);
            part.envmap.put(&mut buffer.2);
        }
        let run_us = started.elapsed().as_secs_f64() * 1e6;
        assert!(buffers == stored, "{name}: pass {pass} differs");
        // The first pass hands everything over.
        if pass == 0 {
            continue;
        }
        by_slot += slot_us;
        by_run += run_us;
        for (list, part) in lists.iter().zip(&colours) {
            changed[0] += list.0.len();
            changed[1] += list.1.len();
            changed[2] += list.2.len();
            untextured += part.changed.len();
            runs += part.lights.spans.len() + part.speculars.spans.len() + part.envmap.spans.len();
            copied +=
                part.lights.values.len() + part.speculars.values.len() + part.envmap.values.len();
        }
    }
    let passes = DRIVE - 1;
    println!(
        "{name:<11} {slots:>7} {:>7} {:>7} {:>7} {:>7} {:>6} {:>7} {:>8.1} {:>8.1}",
        untextured / passes,
        changed[0] / passes,
        changed[1] / passes,
        changed[2] / passes,
        runs / passes,
        copied / passes,
        by_slot / passes as f64,
        by_run / passes as f64,
    );
}

fn main() {
    let root = "nfsu2";
    let globalb = std::fs::read(format!("{root}/GLOBAL/GLOBALB.BUN")).expect("GLOBALB.BUN");
    let mut wanted: Vec<String> = std::env::args().skip(1).collect();
    let levels_only = wanted.iter().any(|arg| arg == "--levels");
    let look_only = wanted.iter().any(|arg| arg == "--look");
    let put_only = wanted.iter().any(|arg| arg == "--put");
    wanted.retain(|arg| arg != "--levels" && arg != "--look" && arg != "--put");
    let names: Vec<String> = if wanted.is_empty() {
        car_suspension::player_car_names(&globalb)
            .into_iter()
            .map(|(_, name)| name)
            .filter(|name| {
                std::path::Path::new(&format!("{root}/CARS/{name}/GEOMETRY.BIN")).exists()
            })
            .collect()
    } else {
        wanted
    };
    if look_only {
        return look(root, &names, &globalb);
    }
    let grey = Image {
        width: SKY_SIDE,
        height: SKY_SIDE,
        rgb: vec![[0.25; 3]; SKY_SIDE * SKY_SIDE],
    };
    let sky = Arc::new(Environment::Sky {
        band: grey.clone(),
        cap: grey,
    });
    if put_only {
        println!(
            "{:<11} {:>7} {:>7} {:>7} {:>7} {:>7} {:>6} {:>7} {:>8} {:>8}",
            "car",
            "slots",
            "untex",
            "lights",
            "specs",
            "envs",
            "runs",
            "copied",
            "slot us",
            "run us"
        );
    } else if !levels_only {
        println!(
            "{:<11} {:>7} {:>7} {:>8} {:>8} {:>8} {:>8} {:>8} {:>8}",
            "car",
            "verts",
            "slots",
            "held KiB",
            "lit KiB",
            "pass KiB",
            "plain us",
            "sky us",
            "pixel us"
        );
    }
    let mut sums = [0f64; 5];
    let mut counted = 0usize;
    for name in names.iter().filter(|_| !levels_only) {
        let geometry = format!("{root}/CARS/{name}/GEOMETRY.BIN");
        let textures = format!("{root}/CARS/{name}/TEXTURES.BIN");
        let asset = match player_car::CarSource::read(&geometry, &textures, &globalb, name)
            .and_then(|mut source| source.build(&car_body::Fitted::default()))
        {
            Ok(asset) => asset,
            Err(error) => {
                println!("{name:<11} failed: {error}");
                continue;
            }
        };
        let mut surfaces = Vec::new();
        let mut parts = Vec::new();
        for (kind, model, mode) in [
            (CarPart::Body, &asset.body_model, LightMode::Full),
            (CarPart::Wheel, &asset.wheel_model, LightMode::Axle),
            (CarPart::Brake, &asset.brake_model, LightMode::Axle),
            (CarPart::RearBrake, &asset.rear_brake_model, LightMode::Axle),
            (CarPart::Hood, &asset.hood_model, LightMode::Full),
        ] {
            if !model.is_empty() {
                parts.push(part_light(kind, model, &asset, &mut surfaces, mode));
            }
        }
        let mut light = CarLight { surfaces, parts }.for_racer();
        if put_only {
            put_in(name, &mut light, &sky);
            continue;
        }
        let size = light.size();
        let (plain, _) = time(&mut light, None, false);
        let (per_vertex, _) = time(&mut light, Some(&sky), false);
        let (per_pixel, result) = time(&mut light, Some(&sky), true);
        println!(
            "{name:<11} {:>7} {:>7} {:>8} {:>8} {:>8} {:>8.0} {:>8.0} {:>8.0}",
            size.vertices,
            size.slots,
            size.held / 1024,
            size.lit / 1024,
            result / 1024,
            plain,
            per_vertex,
            per_pixel,
        );
        sums[0] += size.held as f64;
        sums[1] += size.lit as f64;
        sums[2] += plain;
        sums[3] += per_vertex;
        sums[4] += per_pixel;
        counted += 1;
    }
    if put_only {
        return;
    }
    let n = counted.max(1) as f64;
    if !levels_only {
        println!(
            "\nmean over {counted} cars: {:.0} KiB held, {:.0} KiB once lit; a pass {:.0} us plain, {:.0} us with the sky per vertex, {:.0} us with the cube per pixel (this host)",
            sums[0] / n / 1024.0,
            sums[1] / n / 1024.0,
            sums[2] / n,
            sums[3] / n,
            sums[4] / n,
        );
    }
    levels(root, &names, &globalb);
}

/// The levels-of-detail census: each car's stock solids as a racer loads
/// them (`car_body::select` over the stock picks, `player_car::CarSource`'s
/// A), and the solids `car_lod::Families::level_of` draws for them at B, C
/// and D by `0x634800`'s table and `0x623080`'s gate. `cut` is the picks
/// whose name the file clipped before its level's letter, which the name
/// route could not follow; `no row` is the chosen solids no row of the
/// car's owners names, which still go by name; `shared` the held names a
/// second row names too (the carbon fibre hoods name the plain hood's A).
fn levels(root: &str, names: &[String], globalb: &[u8]) {
    use std::collections::HashSet;
    let (Some(db), Some(owners)) = (
        car_parts_db::PartsDatabase::parse(globalb),
        car_parts_db::OwnerTable::parse(globalb),
    ) else {
        println!("\nno parts database");
        return;
    };
    println!(
        "\n{:<11} {:>6} {:>4} {:>6} {:>6} {:>8} {:>8} {:>8} {:>8}",
        "car", "chosen", "cut", "no row", "shared", "A verts", "B", "C", "D"
    );
    let mut ratios = [0f64; 3];
    let mut counted = 0usize;
    for name in names {
        let Ok(bytes) = std::fs::read(format!("{root}/CARS/{name}/GEOMETRY.BIN")) else {
            continue;
        };
        let Ok(parts) = gizmo_nfs::parse_geometry(&bytes) else {
            continue;
        };
        let headers = car_markers::solid_headers(&bytes);
        let part_names: Vec<&str> = parts.iter().map(|part| part.name.as_str()).collect();
        let hashes = car_body::part_hashes(&part_names, &headers);
        let held: HashSet<u32> = headers.iter().map(|header| header.hash).collect();
        let catalogue = car_body::Catalogue::build(&db, Some(&owners), name, &held);
        let picks = gizmo_nfs::select_stock_car(&parts);
        let stock: Vec<usize> = picks
            .iter()
            .filter(|part| !part.name.to_ascii_uppercase().contains("_DECAL_"))
            .filter_map(|part| parts.iter().position(|p| std::ptr::eq(p, *part)))
            .collect();
        let cut = stock
            .iter()
            .filter(|&&index| {
                let name = &parts[index].name;
                gizmo_nfs::parts::component_key(name).len() == name.len()
            })
            .count();
        let skip = |index: usize| gizmo_nfs::group_of(&parts[index].name) == gizmo_nfs::Grp::Skip;
        let chosen = car_body::select(
            &stock,
            &hashes,
            &skip,
            &catalogue,
            &car_body::Fitted::default(),
        );
        let families =
            car_lod::Families::build(&db, &owners, car_parts_db::bstring_hash(name), &held);
        let mut verts = [0usize; car_lod::LEVELS];
        let mut no_row = 0;
        for (level, sum) in verts.iter_mut().enumerate() {
            let drawn = families.level_of(&chosen, &hashes, &part_names, level, false);
            no_row = no_row.max(drawn.by_name);
            *sum = drawn
                .solids
                .iter()
                .map(|&index| parts[index].positions.len())
                .sum();
        }
        let share = |level: usize| 100.0 * verts[level] as f64 / verts[0].max(1) as f64;
        println!(
            "{name:<11} {:>6} {:>4} {:>6} {:>6} {:>8} {:>7.0}% {:>7.0}% {:>7.0}%",
            chosen.len(),
            cut,
            no_row,
            families.shared,
            verts[0],
            share(1),
            share(2),
            share(3),
        );
        for (level, ratio) in ratios.iter_mut().enumerate() {
            *ratio += share(level + 1);
        }
        counted += 1;
    }
    let n = counted.max(1) as f64;
    println!(
        "mean over {counted} cars: B {:.0}%, C {:.0}%, D {:.0}% of A's vertices",
        ratios[0] / n,
        ratios[1] / n,
        ratios[2] / n
    );
}

/// The `WINDOW` texture's mean colour, which the glass is drawn in.
const WINDOW: [u8; 3] = [44; 3];

/// How many of the body paints each car wears in the third table, beside its
/// own.
const PAINTS: usize = 8;

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|k| a[k] - b[k])
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn unit(v: [f32; 3]) -> [f32; 3] {
    let length = dot(v, v).sqrt().max(1.0e-6);
    v.map(|x| x / length)
}

fn luminance(c: [f32; 3]) -> f32 {
    0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2]
}

/// The third table's groups of faces.
const GROUPS: [&str; 4] = ["skin", "rest of the body", "wheel", "glass"];

/// One group's sums over every view: the views, the pass's mean, what the
/// sky's reflection adds, and each way's mean and how far a car's is off.
#[derive(Clone, Copy, Default)]
struct Sums {
    views: f32,
    pass: f32,
    sky: f32,
    ways: [[f32; 2]; 3],
    /// The spots' tint itself, summed.
    tint: f32,
}

/// The third table.
fn look(root: &str, names: &[String], globalb: &[u8]) {
    let db = car_parts_db::PartsDatabase::parse(globalb).expect("the parts database");
    let paints = car_paint::Catalogue::build(&db);
    let body_paints: Vec<&car_paint::Paint> = paints
        .paints
        .iter()
        .filter(|paint| {
            matches!(
                paint.brand,
                car_paint::Brand::Gloss | car_paint::Brand::Metal | car_paint::Brand::Pearl
            )
        })
        .collect();
    let raw = std::fs::read(format!("{root}/TRACKS/LOC4DYNTEX.BIN")).expect("LOC4DYNTEX.BIN");
    let image = |name: &str| {
        let texture = sky::load(&raw, name)
            .as_ref()
            .and_then(sky::as_world_texture)
            .expect("the night sky");
        Image::from_rgba(
            usize::from(texture.width),
            usize::from(texture.height),
            &texture.rgba,
        )
        .expect("the night sky")
        .at_most(SKY_SIDE)
    };
    let night = Environment::Sky {
        band: image(sky::NIGHT),
        cap: image(sky::NIGHT_CAP),
    };
    let car = car_light::Frame {
        forward: [1.0, 0.0, 0.0],
        left: [0.0, 1.0, 0.0],
        up: [0.0, 0.0, 1.0],
    };
    let lamp = car_light::Lamp {
        position: [2.0, 5.0, 6.0],
        colour: [255, 200, 140],
        inner: 4.0,
        outer: 20.0,
    };
    let lights = [("the key lights", &[][..]), ("and a lamp", &[lamp][..])];
    let mut sums = [[Sums::default(); 4]; 2];
    for (index, name) in names.iter().enumerate() {
        let geometry = format!("{root}/CARS/{name}/GEOMETRY.BIN");
        let textures = format!("{root}/CARS/{name}/TEXTURES.BIN");
        let mut source = match player_car::CarSource::read(&geometry, &textures, globalb, name) {
            Ok(source) => source,
            Err(error) => {
                println!("{name:<11} failed: {error}");
                continue;
            }
        };
        for turn in 0..=PAINTS {
            let paint = turn
                .checked_sub(1)
                .map(|turn| body_paints[(index * 7 + turn * 19) % body_paints.len()]);
            source.set_paint(paint);
            let Ok(asset) = source.build(&car_body::Fitted::default()) else {
                continue;
            };
            let own = own_paint(&asset);
            let spots = racer_colour::Spots::of(&asset, Some(WINDOW));
            let mut line = format!(
                "{name:<11} {:<18}",
                paint.map_or("stock", |paint| paint.name.as_str()),
            );
            for ((_, lamps), sums) in lights.iter().zip(&mut sums) {
                let mut shown = [[0.0f32; 2]; 4];
                for way in 0..8 {
                    // 9 m off and 2.5 m up, looking at the car's middle.
                    let around = way as f32 * std::f32::consts::FRAC_PI_4;
                    let eye = [9.0 * around.cos(), 9.0 * around.sin(), 2.5];
                    let forward = unit(sub([0.0, 0.0, 0.7], eye));
                    let left = unit(cross([0.0, 0.0, 1.0], forward));
                    let camera = car_light::Frame {
                        forward,
                        left,
                        up: cross(forward, left),
                    };
                    let harmonic = car_light::car_harmonic(&camera, &car, [0.0; 3], lamps);
                    // The pass's eye (`racer_look::light_inputs`).
                    let near = unit(eye).map(|axis| axis * car_envmap::EYE_RADIUS[0]);
                    let night = car_light::EnvLookup {
                        environment: &night,
                        turn: [car.forward, car.left, car.up],
                        strength: 1.0,
                    };
                    let old = old_tint(&harmonic, unit(eye), &own);
                    let new = spots.colours(&harmonic, near, 1.0, Some(&night));
                    for (group, sums) in sums.iter_mut().enumerate() {
                        let Some([pass, sky, drawn @ ..]) = seen(
                            &asset,
                            group,
                            &harmonic,
                            near,
                            &night,
                            &[old, new[group], racer_colour::PLAIN[group]],
                        ) else {
                            continue;
                        };
                        sums.views += 1.0;
                        sums.pass += pass;
                        sums.sky += sky;
                        sums.tint += new[group].iter().sum::<f32>() / 3.0;
                        for (way, got) in sums.ways.iter_mut().zip(drawn) {
                            way[0] += got;
                            way[1] += (got - pass).abs();
                        }
                        shown[group][0] += pass / 8.0;
                        shown[group][1] += drawn[1] / 8.0;
                    }
                }
                line += &format!(
                    "  {:.2} drawn {:.2}, {:.2} {:.2}, {:.2} {:.2};",
                    shown[0][0], shown[0][1], shown[1][0], shown[1][1], shown[2][0], shown[2][1],
                );
            }
            println!("{line}");
        }
    }
    for ((name, _), sums) in lights.iter().zip(&sums) {
        for (group, sums) in GROUPS.iter().zip(sums) {
            let mean = |sum: f32| sum / sums.views.max(1.0);
            println!(
                "{name}, the {group}: a pass {:.3} ({:.3} of it the sky's reflection); the diffuse alone {:.3}, a car off {:.3}; the spots' colour {:.3}, a car off {:.3}, its tint {:.2}; the plain colour {:.3}, a car off {:.3}",
                mean(sums.pass),
                mean(sums.sky),
                mean(sums.ways[0][0]),
                mean(sums.ways[0][1]),
                mean(sums.ways[1][0]),
                mean(sums.ways[1][1]),
                mean(sums.tint),
                mean(sums.ways[2][0]),
                mean(sums.ways[2][1]),
            );
        }
    }
}

/// The colour the racers wore before: the diffuse alone, toward the eye.
fn old_tint(
    harmonic: &car_light::Harmonic,
    to_eye: [f32; 3],
    paint: &car_materials::CarShader,
) -> [f32; 3] {
    let e = harmonic.eval(to_eye);
    std::array::from_fn(|i| {
        (e[i] * (paint.diffuse_min[i] + paint.diffuse_range[i] * 0.75)).clamp(0.0, 2.0)
    })
}

/// The shader the most of the body's faces take.
fn own_paint(asset: &player_car::PlayerCarAsset) -> car_materials::CarShader {
    let mut counts = std::collections::HashMap::<u16, usize>::new();
    for triangle in &asset.body_model {
        *counts.entry(triangle.shader).or_default() += 1;
    }
    counts
        .into_iter()
        .max_by_key(|&(shader, count)| (count, std::cmp::Reverse(shader)))
        .and_then(|(shader, _)| asset.shaders.get(usize::from(shader)).copied())
        .unwrap_or(car_materials::MISSING_SHADER)
}

/// The mean luminance of a group's faces an eye toward `eye` sees: as a pass
/// lights them, the sky's reflection of that, and drawn in each of
/// `colours`. `None` where it sees none.
fn seen(
    asset: &player_car::PlayerCarAsset,
    group: usize,
    harmonic: &car_light::Harmonic,
    eye: [f32; 3],
    night: &car_light::EnvLookup,
    colours: &[[f32; 3]; 3],
) -> Option<[f32; 5]> {
    let skins = car_materials::skin_hashes(&asset.name);
    let (triangles, hood, mode) = match group {
        2 => (&asset.wheel_model, &[][..], LightMode::Axle),
        _ => (&asset.body_model, &asset.hood_model[..], LightMode::Full),
    };
    let toward = unit(eye);
    let (mut sum, mut all) = ([0.0f32; 5], 0.0f32);
    for triangle in triangles.iter().chain(hood) {
        let skinned = skins.contains(&triangle.texture_hash);
        let (mut surface, _) = surface(triangle, asset);
        let of = if surface.translucent {
            surface.base = WINDOW.map(|byte| f32::from(byte) / 255.0);
            3
        } else if group == 2 {
            2
        } else {
            usize::from(!skinned)
        };
        if of != group {
            continue;
        }
        let normals = triangle.n.map(unit);
        let mut face = cross(
            sub(triangle.p[1], triangle.p[0]),
            sub(triangle.p[2], triangle.p[0]),
        );
        if dot(face, normals[0]) < 0.0 {
            face = face.map(|x| -x);
        }
        let area = dot(face, toward);
        if area <= 0.0 {
            continue;
        }
        let texture = triangle.texture.and_then(|slot| asset.textures.get(slot));
        let texel = texture.map_or([1.0; 4], |texture| {
            let (width, height) = (texture.width as usize, texture.height as usize);
            let place = |k: usize, size: usize| {
                let middle = triangle.uv.iter().map(|uv| uv[k]).sum::<f32>() / 3.0;
                ((middle.rem_euclid(1.0) * size as f32) as usize).min(size.max(1) - 1)
            };
            let at = (place(1, height) * width + place(0, width)) * 4;
            std::array::from_fn(|k| f32::from(texture.rgba[at + k]) / 255.0)
        });
        if skinned {
            surface.texture_alpha = texel[3];
        }
        let base = surface.base;
        let (mut lit, mut dry) = ([0.0f32; 3], [0.0f32; 3]);
        for (point, &normal) in triangle.p.iter().zip(&normals) {
            for (into, environment) in [(&mut lit, Some(night)), (&mut dry, None)] {
                let (diffuse, added, _) = car_light::shade_reflecting(
                    harmonic,
                    &surface,
                    normal,
                    unit(sub(eye, *point)),
                    mode,
                    1.0,
                    environment,
                );
                for k in 0..3 {
                    into[k] += (texel[k] * diffuse[k] + added[k]).min(1.0) / 3.0;
                }
            }
        }
        sum[0] += area * luminance(lit);
        sum[1] += area * (luminance(lit) - luminance(dry));
        for (sum, colour) in sum[2..].iter_mut().zip(colours) {
            let drawn = std::array::from_fn(|k| (texel[k] * base[k] * colour[k]).min(1.0));
            *sum += area * luminance(drawn);
        }
        all += area;
    }
    (all > 0.0).then(|| sum.map(|sum| sum / all))
}
