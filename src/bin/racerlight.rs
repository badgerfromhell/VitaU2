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
//! Usage: `racerlight [--levels] [CAR ...]` (every car with a folder and a
//! record, else; `--levels` the second table alone); run from the folder
//! holding `nfsu2/`.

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
#[path = "../player_car.rs"]
mod player_car;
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
                    + part.lights.capacity() * 8
                    + part.speculars.capacity() * 8
                    + part.envmap.capacity() * 12
            })
            .sum();
        most = most.max(bytes);
        std::hint::black_box(colours);
        best = best.min(micros);
    }
    (best, most)
}

fn main() {
    let root = "nfsu2";
    let globalb = std::fs::read(format!("{root}/GLOBAL/GLOBALB.BUN")).expect("GLOBALB.BUN");
    let mut wanted: Vec<String> = std::env::args().skip(1).collect();
    let levels_only = wanted.iter().any(|arg| arg == "--levels");
    wanted.retain(|arg| arg != "--levels");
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
    let grey = Image {
        width: SKY_SIDE,
        height: SKY_SIDE,
        rgb: vec![[0.25; 3]; SKY_SIDE * SKY_SIDE],
    };
    let sky = Arc::new(Environment::Sky {
        band: grey.clone(),
        cap: grey,
    });
    if !levels_only {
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
        let triangles: Vec<usize> = parts.iter().map(|part| part.triangle_count()).collect();
        let skip = |index: usize| gizmo_nfs::group_of(&parts[index].name) == gizmo_nfs::Grp::Skip;
        let chosen = car_body::select(
            &stock,
            &hashes,
            &triangles,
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
