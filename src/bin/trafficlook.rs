//! How near one colour a car comes to the original's light on traffic (item
//! 84, `traffic_look`).
//!
//! `0x6162E0` lights a traffic car as `0x48ED60` lights the player's: each
//! vertex the harmonic along its normal through its run's material, the
//! diffuse times the texture and the specular over it. The runtime draws the
//! car's texture at one colour. For every traffic model and skin this takes
//! the skin's painted faces from eyes all round the car, each by the area it
//! shows, and prints their mean luminance as the original lights them beside
//! two colours: the flat 150 of 255 traffic wore before and
//! `traffic_look::tint`; how far a car's mean and how far a face lies from
//! the original's; with the key lights alone and with a street lamp over the
//! car's side. `--runs` lists the solids' runs
//! with their textures and materials, and the mean colour of the textures
//! out of GLOBALB: the windows', the bottom's.
//!
//! Usage: `trafficlook [--runs] [CAR ...]`, from the folder holding `nfsu2/`.

#![allow(dead_code)]

#[path = "../car_light.rs"]
mod car_light;
#[path = "../car_materials.rs"]
mod car_materials;
#[path = "../car_shadow.rs"]
mod car_shadow;
#[path = "../sky.rs"]
mod sky;
#[path = "../traffic_look.rs"]
mod traffic_look;
#[path = "../world_texture_decode.rs"]
mod world_texture_decode;
#[path = "../world_tpk.rs"]
mod world_tpk;

use car_light::{Frame, Harmonic, Lamp};
use car_materials::CarShader;
use std::collections::BTreeMap;

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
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

/// A face the eye sees: the area it shows, its texel at its middle, and the
/// original's colour there.
struct Seen {
    area: f32,
    texel: [f32; 3],
    original: [f32; 3],
}

/// The faces of `material` an eye at `eye` sees.
fn seen(
    part: &gizmo_nfs::NfsMeshPart,
    material: u32,
    shader: &CarShader,
    harmonic: &Harmonic,
    eye: [f32; 3],
    texel: &dyn Fn([f32; 2]) -> [f32; 3],
) -> Vec<Seen> {
    let surface = car_light::Surface {
        shader: *shader,
        base: [1.0; 3],
        texture_alpha: 1.0,
        translucent: false,
        alpha_per_texel: false,
        envmap: false,
    };
    let mut out = Vec::new();
    for run in part.materials.iter().filter(|run| run.shader.0 == material) {
        let end = run.index_offset + run.index_count;
        for tri in part.indices[run.index_offset..end].chunks_exact(3) {
            let p: [[f32; 3]; 3] = std::array::from_fn(|k| part.positions[tri[k] as usize]);
            let n: [[f32; 3]; 3] = std::array::from_fn(|k| unit(part.normals[tri[k] as usize]));
            let uv: [[f32; 2]; 3] = std::array::from_fn(|k| part.uvs[tri[k] as usize]);
            let mut face = cross(sub(p[1], p[0]), sub(p[2], p[0]));
            if dot(face, n[0]) < 0.0 {
                face = face.map(|x| -x);
            }
            let area = dot(face, unit(sub(eye, p[0])));
            if area <= 0.0 {
                continue;
            }
            let (mut diffuse, mut added) = ([0.0f32; 3], [0.0f32; 3]);
            for (point, normal) in p.iter().zip(&n) {
                let (d, a, _) = car_light::shade_split(
                    harmonic,
                    &surface,
                    *normal,
                    unit(sub(eye, *point)),
                    car_light::LightMode::Full,
                    1.0,
                );
                for k in 0..3 {
                    diffuse[k] += d[k] / 3.0;
                    added[k] += a[k] / 3.0;
                }
            }
            let texel = texel(std::array::from_fn(|k| {
                (uv[0][k] + uv[1][k] + uv[2][k]) / 3.0
            }));
            out.push(Seen {
                area,
                texel,
                original: std::array::from_fn(|k| (texel[k] * diffuse[k] + added[k]).min(1.0)),
            });
        }
    }
    out
}

/// The sums over every view: the original's mean, and each colour's mean,
/// how far a car's mean is off and how far a face is.
#[derive(Default)]
struct Sums {
    views: f32,
    original: f32,
    ways: [[f32; 3]; 2],
}

/// GLOBALB's texture packs, whole.
fn global_packs(globalb: &[u8]) -> Vec<Vec<u8>> {
    let word = |at: usize| u32::from_le_bytes(globalb[at..at + 4].try_into().unwrap());
    let (mut packs, mut at) = (Vec::new(), 0);
    while at + 8 <= globalb.len() {
        let end = at + 8 + word(at + 4) as usize;
        if word(at) == 0xB330_0000 && end <= globalb.len() {
            packs.push(globalb[at..end].to_vec());
        }
        at = end;
    }
    packs
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let globalb = std::fs::read("nfsu2/GLOBAL/GLOBALB.BUN")?;
    let table: BTreeMap<u32, (String, CarShader)> = car_materials::parse_material_table(&globalb)
        .into_iter()
        .map(|material| (material.hash, (material.name.clone(), material.shader())))
        .collect();
    let pack = std::fs::read("nfsu2/CARS/TEXTURES.BIN")?;
    let directory = gizmo_nfs::Tpk::directory(&pack)?;
    let mut cars: Vec<String> = std::env::args().skip(1).collect();
    let runs = cars.iter().any(|arg| arg == "--runs");
    cars.retain(|arg| arg != "--runs");
    if cars.is_empty() {
        // Every car of one skin texture and more: the traffic's.
        for entry in std::fs::read_dir("nfsu2/CARS")? {
            let name = entry?.file_name().to_string_lossy().into_owned();
            let skin = car_materials::bstring_hash(&format!("{name}_SKIN1"));
            if directory.iter().any(|entry| entry.hash.0 == skin) {
                cars.push(name);
            }
        }
        cars.sort();
    }
    let car = Frame {
        forward: [1.0, 0.0, 0.0],
        left: [0.0, 1.0, 0.0],
        up: [0.0, 0.0, 1.0],
    };
    // A street lamp 6 m up beside the car.
    let lamp = Lamp {
        position: [2.0, 5.0, 6.0],
        colour: [255, 200, 140],
        inner: 4.0,
        outer: 20.0,
    };
    let lights = [("the key lights", &[][..]), ("and a lamp", &[lamp][..])];
    let mut sums: [Sums; 2] = Default::default();
    let packs = global_packs(&globalb);
    let mut shared = std::collections::BTreeSet::new();
    for name in &cars {
        println!("{name}");
        let Ok(geometry) = std::fs::read(format!("nfsu2/CARS/{name}/GEOMETRY.BIN")) else {
            continue;
        };
        let parts = gizmo_nfs::parse_geometry(&geometry)?;
        for part in parts.iter().filter(|_| runs) {
            for run in &part.materials {
                let (material, shader) = table
                    .get(&run.shader.0)
                    .cloned()
                    .unwrap_or(("?".to_string(), car_materials::MISSING_SHADER));
                println!(
                    "  {:24} tex {:08X} {:4} faces  {:08X} {:16} diffuse {:.2?} +{:.2?} spec {:.2?} +{:.2?} ^{:.1}",
                    part.name,
                    run.hash.0,
                    run.index_count / 3,
                    run.shader.0,
                    material,
                    shader.diffuse_min,
                    shader.diffuse_range,
                    shader.specular_min,
                    shader.specular_range,
                    shader.specular_power,
                );
                if !shared.insert(run.hash.0) {
                    continue;
                }
                let found = world_texture_decode::find_in_packs(&packs, run.hash.0);
                if let Some(found) = found {
                    let texels = (found.rgba.len() / 4).max(1) as f32;
                    let mean: [f32; 4] = std::array::from_fn(|k| {
                        let channel = found.rgba[k..].iter().step_by(4);
                        channel.map(|&v| f32::from(v)).sum::<f32>() / texels / 255.0
                    });
                    println!("    {}: mean {mean:.2?}", found.name);
                }
            }
        }
        let body_name = format!("{name}_BODY_A");
        let Some(body) = parts
            .iter()
            .find(|part| part.name.eq_ignore_ascii_case(&body_name))
        else {
            continue;
        };
        // The paint: the material with the most faces.
        let Some(paint) = body.materials.iter().max_by_key(|run| run.index_count) else {
            continue;
        };
        let shader = table
            .get(&paint.shader.0)
            .map_or(car_materials::MISSING_SHADER, |(_, shader)| *shader);
        let half: [f32; 3] =
            std::array::from_fn(|axis| 0.5 * (body.bbox_max[axis] - body.bbox_min[axis]));
        for skin in 1..=8 {
            let hash = car_materials::bstring_hash(&format!("{name}_SKIN{skin}"));
            let Some(texture) = directory
                .iter()
                .find(|entry| entry.hash.0 == hash)
                .and_then(|entry| gizmo_nfs::Tpk::decode_one(&pack, entry).ok())
            else {
                continue;
            };
            let (width, height) = (texture.width as i32, texture.height as i32);
            let texel = |uv: [f32; 2]| -> [f32; 3] {
                let x = ((uv[0] * width as f32).floor() as i32).rem_euclid(width);
                let y = ((uv[1] * height as f32).floor() as i32).rem_euclid(height);
                let at = ((y * width + x) * 4) as usize;
                std::array::from_fn(|k| f32::from(texture.rgba[at + k]) / 255.0)
            };
            // As the runtime takes it (`traffic_models::Mesh::painted`).
            let faces = body
                .materials
                .iter()
                .filter(|run| run.shader.0 == paint.shader.0)
                .flat_map(|run| {
                    body.indices[run.index_offset..run.index_offset + run.index_count]
                        .chunks_exact(3)
                })
                .map(|tri| {
                    (
                        std::array::from_fn(|k| body.positions[tri[k] as usize]),
                        std::array::from_fn(|k| body.uvs[tri[k] as usize]),
                    )
                });
            let brightness = traffic_look::brightness(
                faces,
                &texture.rgba,
                (texture.width as u32, texture.height as u32),
            );
            let mut line = format!("  skin {skin}, brightness {brightness:.2}:");
            for ((_, lamps), sums) in lights.iter().zip(&mut sums) {
                let (mut original, mut ours) = (0.0f32, [0.0f32; 2]);
                for way in 0..8 {
                    // 9 m off and 2.5 m up, looking at the car's middle.
                    let around = way as f32 * std::f32::consts::FRAC_PI_4;
                    let eye = [9.0 * around.cos(), 9.0 * around.sin(), 2.5];
                    let forward = unit(sub([0.0, 0.0, 0.7], eye));
                    let left = unit(cross([0.0, 0.0, 1.0], forward));
                    let camera = Frame {
                        forward,
                        left,
                        up: cross(forward, left),
                    };
                    let harmonic = car_light::car_harmonic(&camera, &car, [0.0; 3], lamps);
                    let faces = seen(body, paint.shader.0, &shader, &harmonic, eye, &texel);
                    let all: f32 = faces.iter().map(|face| face.area).sum();
                    let mean = |of: &dyn Fn(&Seen) -> f32| {
                        faces.iter().map(|face| face.area * of(face)).sum::<f32>() / all
                    };
                    let right = mean(&|face| luminance(face.original));
                    sums.views += 1.0;
                    sums.original += right;
                    original += right / 8.0;
                    let colours = [
                        [150.0 / 255.0; 3],
                        traffic_look::tint(&harmonic, eye, half, &shader, brightness),
                    ];
                    for ((way, colour), ours) in sums.ways.iter_mut().zip(colours).zip(&mut ours) {
                        let drawn = |face: &Seen| {
                            luminance(std::array::from_fn(|k| {
                                (face.texel[k] * colour[k]).min(1.0)
                            }))
                        };
                        let got = mean(&drawn);
                        way[0] += got;
                        way[1] += (got - right).abs();
                        way[2] += mean(&|face| (drawn(face) - luminance(face.original)).abs());
                        *ours += got / 8.0;
                    }
                }
                line += &format!("  {original:.2} drawn {:.2}", ours[1]);
            }
            println!("{line}");
        }
    }
    for ((name, _), sums) in lights.iter().zip(&sums) {
        println!(
            "{name}: over {} views the original's mean is {:.3}",
            sums.views,
            sums.original / sums.views
        );
        for (name, way) in ["flat 0.588", "traffic_look"].iter().zip(&sums.ways) {
            let [mean, car, face] = way.map(|sum| sum / sums.views);
            println!("  {name:12} {mean:.3}, a car off {car:.3}, a face off {face:.3}");
        }
    }
    Ok(())
}
