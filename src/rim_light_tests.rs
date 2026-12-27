//! A painted rim in the Graphics shop, lit as `car_light_job` lights it: by
//! its own normals where it stands ([`crate::car_light::Stand`]), against the
//! one light averaged over a turn it took there until 2026-12-26, which left
//! every paint flat and grey beside the original's (the Author's pictures of
//! both games, 2026-12-26).

use crate::car_light::{self, LightMode, LitMesh, LitVertex, Stand, Surface};
use crate::{car_envmap, car_paint, garage_camera, garage_views, player_car, shop_set};

const ROOT: &str = "../nfsu2";

struct Rim {
    texels: Vec<Option<[f32; 3]>>,
    mesh: LitMesh,
    surfaces: Vec<Surface>,
    /// The wheel on the car's right, at the rear.
    model: [f32; 16],
}

fn rim(paint: &str) -> Option<Rim> {
    let raw = std::fs::read(format!("{ROOT}/GLOBAL/GlobalB.lzc")).ok()?;
    let globalb = gizmo_nfs::compression::decompress(&raw).expect("GlobalB");
    let paints = car_paint::Catalogue::parse(&globalb).expect("the paints");
    let paint = paints
        .paints
        .iter()
        .find(|each| each.name == paint)
        .expect("a paint");
    let mut source = player_car::CarSource::read(
        &format!("{ROOT}/CARS/MIATA/GEOMETRY.BIN"),
        &format!("{ROOT}/CARS/MIATA/TEXTURES.BIN"),
        &globalb,
        "MIATA",
    )
    .expect("the car");
    source.set_rim(Some(crate::car_parts_db::bstring_hash(
        "5ZIGEN_STYLE01_18_24",
    )));
    source.set_component_paint(car_paint::Area::Rim, Some(paint));
    let asset = source
        .build(&crate::car_body::Fitted::default())
        .expect("built");
    let faces = &asset.wheel_model;
    let mut surfaces = Vec::new();
    let mut slots = Vec::new();
    let mut texels = Vec::new();
    for face in faces {
        let surface = Surface {
            shader: *asset
                .shaders
                .get(usize::from(face.shader))
                .expect("a shader"),
            base: if face.texture.is_some() {
                [1.0; 3]
            } else {
                face.base_color.map(|byte| f32::from(byte) / 255.0)
            },
            texture_alpha: 1.0,
            translucent: false,
            alpha_per_texel: false,
            envmap: face.envmap,
        };
        let index = surfaces
            .iter()
            .position(|known| *known == surface)
            .unwrap_or_else(|| {
                surfaces.push(surface);
                surfaces.len() - 1
            });
        for corner in 0..3 {
            slots.push(LitVertex {
                position: face.p[corner],
                normal: face.n[corner],
                surface: index as u16,
                mode: LightMode::Axle,
            });
            texels.push(face.texture.and_then(|slot| {
                let texture = asset.textures.get(slot)?;
                let (w, h) = (texture.width as usize, texture.height as usize);
                let at = |v: f32, n: usize| ((v.rem_euclid(1.0) * n as f32) as usize).min(n - 1);
                let [u, v] = face.uv[corner];
                let texel = (at(v, h) * w + at(u, w)) * 4;
                let rgba = texture.rgba.get(texel..texel + 3)?;
                Some(std::array::from_fn(|k| f32::from(rgba[k]) / 255.0))
            }));
        }
    }
    let wheel = &asset.handling.wheels[2];
    let scale = wheel.radius / asset.wheel_source_radius;
    let side = player_car::wheel_mesh_lateral_scale(wheel.lateral);
    Some(Rim {
        texels,
        mesh: LitMesh::build(slots),
        surfaces,
        model: [
            scale,
            0.0,
            0.0,
            0.0,
            0.0,
            scale * side,
            0.0,
            0.0,
            0.0,
            0.0,
            scale,
            0.0,
            wheel.fore_aft,
            wheel.lateral,
            wheel.ride_height,
            1.0,
        ],
    })
}

#[test]
fn a_painted_rim_takes_the_shops_light() {
    let Ok(raw) = std::fs::read(format!("{ROOT}/FRONTEND/FrontB.lzc")) else {
        return;
    };
    let frontb = gizmo_nfs::compression::decompress(&raw).expect("FrontB");
    let lights =
        shop_set::lights_for(&shop_set::set_lights(&frontb), "PaintShop01").expect("lights");
    let pack = std::fs::read(format!("{ROOT}/FRONTEND/ENVMAPS/Showroom.bin")).expect("the cube");
    let cube = car_light::cube_from_pack(&pack, 64).expect("a cube");
    let unit = |v: [f32; 3]| {
        let length = v.iter().map(|x| x * x).sum::<f32>().sqrt();
        v.map(|x| x / length)
    };
    let cross = |a: [f32; 3], b: [f32; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let view = garage_views::lookup(0, false, 73, None).expect("the rims' view");
    let forward = unit(std::array::from_fn(|k| view.look[k] - view.eye[k]));
    let right = unit(cross(forward, [0.0, 0.0, 1.0]));
    let up = cross(right, forward);
    let (sin, cos) = view.turntable.to_radians().sin_cos();
    let car = car_light::Frame {
        forward: [cos, sin, 0.0],
        left: [-sin, cos, 0.0],
        up: [0.0, 0.0, 1.0],
    };
    let harmonic = car_light::car_harmonic_keys(
        &lights,
        &car_light::Frame {
            forward,
            left: right.map(|x| -x),
            up,
        },
        &car,
        [0.0; 3],
        &[],
        &car_light::Scales::ORIGINAL,
    );
    let spot = garage_camera::CAR_SPOT;
    let model = [
        cos, sin, 0.0, 0.0, -sin, cos, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, spot[0], spot[1], 0.394, 1.0,
    ];
    let eye = car_envmap::local_eye(&model, view.eye, true);
    let axes = car_envmap::ViewAxes::from_camera(right, up, forward);
    let lookup = car_light::EnvLookup {
        environment: &cube,
        turn: [car.forward, car.left, car.up].map(|axis| axes.to_cube(axis)),
        strength: 1.0,
    };
    let identity = [
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ];
    for name in ["RIMS_L1_COLOR01", "RIMS_L1_COLOR04", "RIMS_L1_COLOR09"] {
        let mut rim = rim(name).expect("a painted rim");
        let mut on = rim.model;
        // The side the eye is on.
        if (on[13] < 0.0) != (eye[1] < 0.0) {
            on[13] = -on[13];
            on[5] = -on[5];
        }
        let stand = Stand::of(&identity, &on).expect("a stand");
        let mut top = Vec::new();
        for placed in [false, true] {
            let count = rim.mesh.vertices.len();
            rim.mesh.light_with(
                &harmonic,
                &rim.surfaces,
                eye,
                1.0,
                1.0,
                Some(&lookup),
                None,
                placed.then_some(&stand),
                0..count,
            );
            // Every corner's colour as the wheel is drawn, brightest last.
            let byte = |word: u32, k: usize| ((word >> (8 * k)) & 0xFF) as f32 / 255.0;
            let mut lit: Vec<f32> = rim
                .mesh
                .slots
                .iter()
                .zip(&rim.texels)
                .map(|(slot, texel)| {
                    let (slot, texel) = (*slot as usize, texel.unwrap_or([1.0; 3]));
                    (0..3)
                        .map(|k| {
                            (2.0 * byte(rim.mesh.diffuses[slot], k) * texel[k]
                                + byte(rim.mesh.speculars[slot], k))
                            .min(1.0)
                        })
                        .sum::<f32>()
                        / 3.0
                })
                .collect();
            lit.sort_by(f32::total_cmp);
            top.push(lit[lit.len() * 98 / 100]);
        }
        println!("{name}: {:.2} averaged, {:.2} standing", top[0], top[1]);
        assert!(top[1] > 0.7 && top[1] > top[0] * 1.2, "{name}: {top:.2?}");
    }
}
