//! What the car looks like under the original's light (items 40 and 16),
//! drawn on the host so a change to `car_light` can be looked at before it
//! reaches the device.
//!
//! Renders the stock car from the chase camera's place, the runtime's old
//! shading (`car_materials::shade_car`, the `abs()` key light) beside
//! `car_light`'s harmonic, once in the open and once under a street lamp, to
//! a PNG. Textured faces sample their texture; the environment cube, which
//! the runtime does not draw, is left out of both. Also times the lighting
//! pass over the car's distinct vertices.
//!
//! Usage:
//!   carlightrender <CAR dir> <GlobalB.lzc> <out.png> [yaw degrees] [SLOT=LABEL] [distance m]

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
#[allow(dead_code)]
#[path = "../car_hood.rs"]
mod car_hood;
#[path = "../car_hull.rs"]
#[allow(dead_code)]
mod car_hull;
#[path = "../car_light.rs"]
mod car_light;
#[allow(dead_code)]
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
#[allow(dead_code)]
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
#[path = "../crc32.rs"]
mod crc32;
#[path = "../geometry_pieces.rs"]
mod geometry_pieces;
#[allow(dead_code)]
#[path = "../language.rs"]
mod language;
#[path = "../player_car.rs"]
mod player_car;
#[path = "../shop_prices.rs"]
mod shop_prices;
#[path = "../sky.rs"]
mod sky;
#[allow(dead_code)]
#[path = "../world_anim.rs"]
mod world_anim;
#[path = "../world_texture_decode.rs"]
mod world_texture_decode;
#[path = "../world_tpk.rs"]
mod world_tpk;

use car_light::{Frame, Harmonic, Lamp, LightMode, LitMesh, LitVertex, Surface};
use car_materials::SurfaceClass;
use player_car::{CarTriangle, PlayerCarAsset};
use std::env;
use std::time::Instant;

const WIDTH: usize = 720;
const HEIGHT: usize = 450;

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn normalised(v: [f32; 3]) -> [f32; 3] {
    let length = dot(v, v).sqrt().max(1e-9);
    [v[0] / length, v[1] / length, v[2] / length]
}

/// A triangle ready to draw: its corners, their colours, and its texture.
struct Draw {
    p: [[f32; 3]; 3],
    colour: [[f32; 4]; 3],
    uv: [[f32; 2]; 3],
    texture: Option<usize>,
}

struct Camera {
    eye: [f32; 3],
    right: [f32; 3],
    up: [f32; 3],
    forward: [f32; 3],
}

impl Camera {
    fn looking(eye: [f32; 3], target: [f32; 3]) -> Self {
        let forward = normalised(sub(target, eye));
        let right = normalised(cross(forward, [0.0, 0.0, 1.0]));
        let up = cross(right, forward);
        Camera {
            eye,
            right,
            up,
            forward,
        }
    }

    fn frame(&self) -> Frame {
        Frame {
            forward: self.forward,
            left: [-self.right[0], -self.right[1], -self.right[2]],
            up: self.up,
        }
    }

    /// Screen x, y and depth.
    fn project(&self, p: [f32; 3]) -> Option<[f32; 3]> {
        let relative = sub(p, self.eye);
        let depth = dot(relative, self.forward);
        if depth < 0.1 {
            return None;
        }
        let scale = (HEIGHT as f32 * 0.5) / (34f32.to_radians() * 0.5).tan();
        Some([
            WIDTH as f32 * 0.5 + dot(relative, self.right) / depth * scale,
            HEIGHT as f32 * 0.5 - dot(relative, self.up) / depth * scale,
            depth,
        ])
    }
}

struct Image {
    rgb: Vec<[u8; 3]>,
    depth: Vec<f32>,
}

impl Image {
    fn new() -> Self {
        Image {
            rgb: vec![[18, 20, 28]; WIDTH * HEIGHT],
            depth: vec![f32::INFINITY; WIDTH * HEIGHT],
        }
    }

    fn draw(&mut self, camera: &Camera, draw: &Draw, textures: &[Texture]) {
        let Some(a) = camera.project(draw.p[0]) else {
            return;
        };
        let Some(b) = camera.project(draw.p[1]) else {
            return;
        };
        let Some(c) = camera.project(draw.p[2]) else {
            return;
        };
        let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        if area.abs() < 1e-6 {
            return;
        }
        let min_x = a[0].min(b[0]).min(c[0]).floor().max(0.0) as usize;
        let max_x = a[0].max(b[0]).max(c[0]).ceil().min(WIDTH as f32 - 1.0) as usize;
        let min_y = a[1].min(b[1]).min(c[1]).floor().max(0.0) as usize;
        let max_y = a[1].max(b[1]).max(c[1]).ceil().min(HEIGHT as f32 - 1.0) as usize;
        if min_x > max_x || min_y > max_y {
            return;
        }
        let texture = draw.texture.and_then(|slot| textures.get(slot));
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let w0 = ((b[0] - px) * (c[1] - py) - (b[1] - py) * (c[0] - px)) / area;
                let w1 = ((c[0] - px) * (a[1] - py) - (c[1] - py) * (a[0] - px)) / area;
                let w2 = 1.0 - w0 - w1;
                if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                    continue;
                }
                // Perspective-correct weights.
                let (q0, q1, q2) = (w0 / a[2], w1 / b[2], w2 / c[2]);
                let sum = q0 + q1 + q2;
                let (q0, q1, q2) = (q0 / sum, q1 / sum, q2 / sum);
                let depth = 1.0 / sum;
                let at = y * WIDTH + x;
                if depth >= self.depth[at] {
                    continue;
                }
                let mut colour = [0.0f32; 4];
                for k in 0..4 {
                    colour[k] =
                        draw.colour[0][k] * q0 + draw.colour[1][k] * q1 + draw.colour[2][k] * q2;
                }
                let mut texel = [1.0f32; 4];
                if let Some(texture) = texture {
                    let u = draw.uv[0][0] * q0 + draw.uv[1][0] * q1 + draw.uv[2][0] * q2;
                    let v = draw.uv[0][1] * q0 + draw.uv[1][1] * q1 + draw.uv[2][1] * q2;
                    let (w, h) = (texture.width as usize, texture.height as usize);
                    if w > 0 && h > 0 && texture.rgba.len() >= w * h * 4 {
                        let tx = ((u.rem_euclid(1.0) * w as f32) as usize).min(w - 1);
                        let ty = ((v.rem_euclid(1.0) * h as f32) as usize).min(h - 1);
                        let t = (ty * w + tx) * 4;
                        texel = [
                            texture.rgba[t] as f32 / 255.0,
                            texture.rgba[t + 1] as f32 / 255.0,
                            texture.rgba[t + 2] as f32 / 255.0,
                            texture.rgba[t + 3] as f32 / 255.0,
                        ];
                    }
                }
                let alpha = (colour[3] * texel[3]).clamp(0.0, 1.0);
                if alpha < 0.02 {
                    continue;
                }
                let old = self.rgb[at];
                let mut out = [0u8; 3];
                for k in 0..3 {
                    let value = (colour[k] * texel[k]).clamp(0.0, 1.0) * 255.0;
                    out[k] = (value * alpha + old[k] as f32 * (1.0 - alpha)) as u8;
                }
                self.rgb[at] = out;
                if alpha > 0.5 {
                    self.depth[at] = depth;
                }
            }
        }
    }
}

/// A texture as the preview samples it.
struct Texture {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

/// The texture packs in `GLOBALB.BUN` beside the `GlobalB.lzc` given.
fn global_packs(globalb_lzc: &str) -> Vec<Vec<u8>> {
    let bundle = std::path::Path::new(globalb_lzc).with_file_name("GLOBALB.BUN");
    let Ok(bytes) = std::fs::read(bundle) else {
        return Vec::new();
    };
    let mut packs = Vec::new();
    let mut at = 0usize;
    while at + 8 <= bytes.len() {
        let id = u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        let size = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().unwrap()) as usize;
        if at + 8 + size > bytes.len() {
            break;
        }
        if id == 0xB330_0000 {
            packs.push(bytes[at..at + 8 + size].to_vec());
        }
        at += 8 + size;
    }
    packs
}

/// The surface a triangle is lit as, the runtime's `car_surface`: the
/// shader, and what its texture stands in for.
fn surface_of(asset: &PlayerCarAsset, triangle: &CarTriangle, glass: Option<[u8; 3]>) -> Surface {
    let is_glass = triangle.surface == SurfaceClass::Glass;
    let base = if triangle.texture.is_some() {
        [255; 3]
    } else if is_glass {
        glass.unwrap_or(triangle.base_color)
    } else {
        triangle.base_color
    };
    Surface {
        shader: asset.shaders[usize::from(triangle.shader)],
        base: base.map(|byte| f32::from(byte) / 255.0),
        texture_alpha: if is_glass {
            car_materials::WINDOW_TEXTURE_ALPHA
        } else {
            1.0
        },
        translucent: is_glass,
        alpha_per_texel: false,
        envmap: triangle.envmap,
    }
}

/// The global `WINDOW` texture's mean colour.
fn window_colour(packs: &[Vec<u8>]) -> Option<[u8; 3]> {
    world_texture_decode::find_in_packs(
        packs,
        car_materials::bstring_hash(car_materials::WINDOW_TEXTURE),
    )?
    .mean_rgb()
}

fn old_colour(triangle: &CarTriangle) -> [f32; 4] {
    if triangle.texture.is_some() {
        return [1.0; 4];
    }
    let lit = car_materials::shade_car(triangle.p, triangle.base_color, triangle.surface);
    let alpha = f32::from(car_materials::surface_alpha(triangle.surface)) / 255.0;
    [
        f32::from(lit[0]) / 255.0,
        f32::from(lit[1]) / 255.0,
        f32::from(lit[2]) / 255.0,
        alpha,
    ]
}

/// The body in model space and the four wheels placed, each with its mode.
fn car_triangles(asset: &PlayerCarAsset) -> Vec<(CarTriangle, LightMode)> {
    let mut out = asset
        .body_model
        .iter()
        .cloned()
        .map(|triangle| (triangle, LightMode::Full))
        .collect::<Vec<_>>();
    for (index, wheel) in asset.handling.wheels.iter().enumerate() {
        let tyre = asset
            .handling
            .handling
            .tyre_width_m
            .get(index)
            .copied()
            .unwrap_or(0.205);
        let lateral = player_car::wheel_contact_lateral(wheel.lateral, tyre);
        let side = player_car::wheel_mesh_lateral_scale(lateral);
        let scale = wheel.radius / asset.wheel_source_radius.max(0.001);
        for triangle in &asset.wheel_model {
            let mut placed = triangle.clone();
            for corner in 0..3 {
                let p = triangle.p[corner];
                placed.p[corner] = [
                    wheel.fore_aft + p[0] * scale,
                    lateral + p[1] * scale * side,
                    wheel.ride_height + p[2] * scale,
                ];
                let n = triangle.n[corner];
                placed.n[corner] = [n[0], n[1] * side, n[2]];
            }
            out.push((placed, LightMode::Axle));
        }
    }
    out
}

fn render(
    textures: &[Texture],
    camera: &Camera,
    triangles: &[(CarTriangle, LightMode)],
    colours: impl Fn(usize, &CarTriangle) -> [[f32; 4]; 3],
) -> Image {
    let mut image = Image::new();
    // Opaque first, then the glass over it, far to near.
    let mut order = (0..triangles.len()).collect::<Vec<_>>();
    let glass = |index: usize| triangles[index].0.surface == SurfaceClass::Glass;
    let distance = |index: usize| {
        let p = triangles[index].0.p;
        let centre = [
            (p[0][0] + p[1][0] + p[2][0]) / 3.0,
            (p[0][1] + p[1][1] + p[2][1]) / 3.0,
            (p[0][2] + p[1][2] + p[2][2]) / 3.0,
        ];
        dot(sub(centre, camera.eye), sub(centre, camera.eye))
    };
    order.sort_by(|&a, &b| {
        glass(a)
            .cmp(&glass(b))
            .then(distance(b).total_cmp(&distance(a)))
    });
    for index in order {
        let (triangle, _) = &triangles[index];
        image.draw(
            camera,
            &Draw {
                p: triangle.p,
                colour: colours(index, triangle),
                uv: triangle.uv,
                texture: triangle.texture,
            },
            textures,
        );
    }
    image
}

fn write_png(path: &str, width: usize, height: usize, rgb: &[[u8; 3]]) {
    let mut raw = Vec::with_capacity((width * 3 + 1) * height);
    for row in rgb.chunks(width) {
        raw.push(0);
        for pixel in row {
            raw.extend_from_slice(pixel);
        }
    }
    // zlib, stored blocks.
    let mut zlib = vec![0x78, 0x01];
    for (index, block) in raw.chunks(65_535).enumerate() {
        let last = index == raw.len().div_ceil(65_535) - 1;
        zlib.push(u8::from(last));
        let length = block.len() as u16;
        zlib.extend_from_slice(&length.to_le_bytes());
        zlib.extend_from_slice(&(!length).to_le_bytes());
        zlib.extend_from_slice(block);
    }
    let (mut s1, mut s2) = (1u32, 0u32);
    for byte in &raw {
        s1 = (s1 + u32::from(*byte)) % 65_521;
        s2 = (s2 + s1) % 65_521;
    }
    zlib.extend_from_slice(&((s2 << 16) | s1).to_be_bytes());
    let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut chunk = |kind: &[u8; 4], data: &[u8]| {
        png.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let mut body = kind.to_vec();
        body.extend_from_slice(data);
        png.extend_from_slice(&body);
        png.extend_from_slice(&crc32::checksum(&body).to_be_bytes());
    };
    let mut header = Vec::new();
    header.extend_from_slice(&(width as u32).to_be_bytes());
    header.extend_from_slice(&(height as u32).to_be_bytes());
    header.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(b"IHDR", &header);
    chunk(b"IDAT", &zlib);
    chunk(b"IEND", &[]);
    std::fs::write(path, png).expect("png write");
}

fn main() {
    let args = env::args().skip(1).collect::<Vec<_>>();
    if args.len() < 3 {
        eprintln!(
            "Usage: carlightrender <CAR dir> <GlobalB.lzc> <out.png> [yaw degrees] [SLOT=LABEL] [distance m]"
        );
        std::process::exit(1);
    }
    let folder = args[0].trim_end_matches('/');
    let name = folder.rsplit('/').next().unwrap_or("240SX");
    // A body part fitted, as `SLOT=LABEL` after the yaw (`tail=SPORTGLOW`,
    // the slot's run-log name), to look at a lamp or a kit.
    let mut asset = match args.get(4).and_then(|spec| spec.split_once('=')) {
        Some((slot, label)) => {
            let raw = std::fs::read(&args[1]).expect("GLOBALB");
            let globalb = gizmo_nfs::compression::decompress(&raw).expect("GLOBALB unpacks");
            let mut source = player_car::CarSource::read(
                &format!("{folder}/GEOMETRY.BIN"),
                &format!("{folder}/TEXTURES.BIN"),
                &globalb,
                name,
            )
            .expect("car reads");
            let slot = car_body::BodySlot::from_log(slot).expect("a slot's log name");
            let mut fitted = car_body::Fitted::default();
            fitted.choice[slot.index()] = source
                .catalogue
                .options(slot)
                .iter()
                .position(|option| option.label == label)
                .expect("the label is offered");
            source.build(&fitted).expect("car builds")
        }
        None => PlayerCarAsset::load(
            &format!("{folder}/GEOMETRY.BIN"),
            &format!("{folder}/TEXTURES.BIN"),
            &args[1],
            name,
        )
        .expect("car loads"),
    };
    // The car's own textures, then its global ones as the runtime binds
    // them (item 52).
    let packs = global_packs(&args[1]);
    let mut textures = asset
        .textures
        .iter()
        .map(|texture| Texture {
            width: texture.width,
            height: texture.height,
            rgba: texture.rgba.clone(),
        })
        .collect::<Vec<_>>();
    let mut found = std::collections::BTreeMap::new();
    for hash in asset.wanted_global_textures() {
        let Some(decoded) = world_texture_decode::find_in_packs(&packs, hash) else {
            continue;
        };
        let Ok(rgba) = decoded.rgba_for_upload() else {
            continue;
        };
        if car_materials::carries_an_image(&rgba) {
            found.insert(hash, player_car::GlobalTexture::Bound(textures.len()));
            textures.push(Texture {
                width: u32::from(decoded.width),
                height: u32::from(decoded.height),
                rgba: rgba.into_owned(),
            });
            println!("global texture {} bound", decoded.name);
        } else if let Some(colour) = decoded.mean_rgb() {
            found.insert(hash, player_car::GlobalTexture::Flat(colour));
            println!("global texture {} flat {:?}", decoded.name, colour);
        }
    }
    asset.bind_global_textures(&found);
    let yaw = args
        .get(3)
        .and_then(|value| value.parse::<f32>().ok())
        .unwrap_or(-30.0)
        .to_radians();
    // The eye's distance, after the part: 6.2 m, the chase camera's.
    let distance = args
        .get(5)
        .and_then(|value| value.parse::<f32>().ok())
        .unwrap_or(6.2);
    let target = [0.0, 0.0, 0.55];
    let eye = [
        target[0] - distance * yaw.cos(),
        target[1] - distance * yaw.sin(),
        if distance < 6.2 { 0.9 } else { 2.1 },
    ];
    let camera = Camera::looking(eye, target);
    let triangles = car_triangles(&asset);

    // One surface per shader, colour and glass, as the runtime shares them.
    let glass = window_colour(&packs);
    println!("WINDOW colour {glass:?}");
    let mut surfaces = Vec::<Surface>::new();
    let surface_index = triangles
        .iter()
        .map(|(triangle, _)| {
            let surface = surface_of(&asset, triangle, glass);
            match surfaces.iter().position(|known| *known == surface) {
                Some(index) => index as u16,
                None => {
                    surfaces.push(surface);
                    (surfaces.len() - 1) as u16
                }
            }
        })
        .collect::<Vec<_>>();
    let mesh_of = || {
        LitMesh::build(
            triangles
                .iter()
                .enumerate()
                .flat_map(|(index, (triangle, mode))| {
                    let surface = surface_index[index];
                    (0..3).map(move |corner| LitVertex {
                        position: triangle.p[corner],
                        normal: triangle.n[corner],
                        surface,
                        mode: *mode,
                    })
                }),
        )
    };
    let car_frame = Frame {
        forward: [1.0, 0.0, 0.0],
        left: [0.0, 1.0, 0.0],
        up: [0.0, 0.0, 1.0],
    };
    let lamp = Lamp {
        position: [3.0, 4.0, 8.0],
        colour: [150, 150, 150],
        inner: 10.0,
        outer: 30.0,
    };
    let mut panels = Vec::new();
    panels.push(render(&textures, &camera, &triangles, |_, triangle| {
        [old_colour(triangle); 3]
    }));
    let mut timing = String::new();
    for lamps in [Vec::new(), vec![lamp]] {
        let harmonic: Harmonic =
            car_light::car_harmonic(&camera.frame(), &car_frame, [0.0; 3], &lamps);
        let mut mesh = mesh_of();
        let started = Instant::now();
        let rounds = 50;
        for _ in 0..rounds {
            mesh.light(
                &harmonic,
                &surfaces,
                camera.eye,
                1.0,
                0..mesh.vertices.len(),
            );
        }
        timing = format!(
            "{} distinct vertices of {} slots, {:.1} us a pass on this host",
            mesh.vertices.len(),
            mesh.slots.len(),
            started.elapsed().as_secs_f64() * 1e6 / rounds as f64
        );
        panels.push(render(&textures, &camera, &triangles, |index, triangle| {
            let mut out = [[0.0f32; 4]; 3];
            for corner in 0..3 {
                let packed = mesh.slot_colour(index * 3 + corner);
                let byte = |shift: u32| ((packed >> shift) & 0xFF) as f32 / 255.0;
                let alpha = if triangle.surface == SurfaceClass::Glass {
                    byte(24)
                } else {
                    1.0
                };
                out[corner] = [byte(0), byte(8), byte(16), alpha];
            }
            out
        }));
    }
    println!("{timing}");
    // Old, new in the open, new under a lamp: side by side.
    let total = WIDTH * panels.len();
    let mut rgb = vec![[0u8; 3]; total * HEIGHT];
    for (column, panel) in panels.iter().enumerate() {
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                rgb[y * total + column * WIDTH + x] = panel.rgb[y * WIDTH + x];
            }
        }
    }
    write_png(&args[2], total, HEIGHT, &rgb);
    println!("wrote {} ({}x{})", args[2], total, HEIGHT);
}
