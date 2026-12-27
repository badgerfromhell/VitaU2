//! The Decal Shop's view of the windshield, ours (the Author, 2026-12-26):
//! the original's stands low before the car, where the glass reflects the
//! showroom's ceiling lamps back at it, white from edge to edge over the
//! decal being placed. A turn does not lose them, the lamps lying all round
//! overhead; a camera over the hood looking down on the glass does, seeing
//! it nearly square on.

use crate::garage_views::View;

/// The camera's height over the glass, degrees; the original's view's is
/// about 10.5. The least that takes the lamps off every car's glass.
const ELEVATION: f32 = 58.0;
/// Its distance from the glass, metres, under the sets' ceilings (5.1 m).
const REACH: f32 = 3.7;
/// How far the frame's middle lies over the glass's, metres: the shop's
/// lists cover more of the frame's top than of its foot.
const OVER: f32 = 0.11;
/// How much more of the frame than the original's field takes, so a tall
/// windshield stays clear of the lists over and under it.
const WIDER: f32 = 1.3;

/// The original's `view` of the windshield from over the hood, `glass` its
/// middle in the set, the field widened to keep the glass near the size it
/// had.
pub fn windshield(view: View, glass: [f32; 3]) -> View {
    let from = (0..3)
        .map(|axis| (view.eye[axis] - glass[axis]).powi(2))
        .sum::<f32>()
        .sqrt();
    let (sin, cos) = ELEVATION.to_radians().sin_cos();
    let half = (view.fov.to_radians() * 0.5).tan() * from / REACH * WIDER;
    View {
        fov: 2.0 * half.atan().to_degrees(),
        look: [glass[0], glass[1] + OVER * sin, glass[2] + OVER * cos],
        eye: [
            glass[0],
            glass[1] - REACH * cos + OVER * sin,
            glass[2] + REACH * sin + OVER * cos,
        ],
        ..view
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{car_envmap, car_light, car_materials, garage_camera, garage_views, shop_set};

    const ROOT: &str = "../nfsu2";

    /// The Graphics Shop's lights and the front end's cube.
    struct Shop {
        lights: [car_light::KeyLight; 3],
        cube: car_light::Environment,
    }

    fn shop() -> Option<Shop> {
        let raw = std::fs::read(format!("{ROOT}/FRONTEND/FrontB.lzc")).ok()?;
        let frontb = gizmo_nfs::compression::decompress(&raw).ok()?;
        let lights = shop_set::lights_for(&shop_set::set_lights(&frontb), "PaintShop01")?;
        let pack = std::fs::read(format!("{ROOT}/FRONTEND/ENVMAPS/Showroom.bin")).ok()?;
        Some(Shop {
            lights,
            cube: car_light::cube_from_pack(&pack, 64)?,
        })
    }

    /// The windshield's faces, the glass's surface and its middle.
    fn glass(car: &str) -> Option<(Vec<[([f32; 3], [f32; 3]); 3]>, car_light::Surface, [f32; 3])> {
        let asset = crate::player_car::PlayerCarAsset::load(
            &format!("{ROOT}/CARS/{car}/GEOMETRY.BIN"),
            &format!("{ROOT}/CARS/{car}/TEXTURES.BIN"),
            &format!("{ROOT}/GLOBAL/GlobalB.lzc"),
            car,
        )
        .ok()?;
        let faces: Vec<_> = asset
            .body_model
            .iter()
            .filter(|face| {
                face.surface == car_materials::SurfaceClass::Glass
                    && face.n.iter().all(|n| n[0] > 0.25 && n[2] > 0.25)
            })
            .collect();
        let first = faces.first()?;
        let surface = car_light::Surface {
            shader: *asset.shaders.get(usize::from(first.shader))?,
            base: [1.0; 3],
            texture_alpha: car_materials::WINDOW_TEXTURE_ALPHA,
            translucent: true,
            alpha_per_texel: false,
            envmap: first.envmap,
        };
        let faces = faces
            .iter()
            .map(|face| std::array::from_fn(|k| (face.p[k], face.n[k])))
            .collect();
        Some((faces, surface, asset.windshield?))
    }

    /// A car's origin over the set's on its disc, the 240SX's.
    const LIFT: f32 = 0.394;

    fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
        std::array::from_fn(|axis| a[axis] - b[axis])
    }

    fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
        (0..3).map(|axis| a[axis] * b[axis]).sum()
    }

    fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    }

    fn unit(v: [f32; 3]) -> [f32; 3] {
        let length = dot(v, v).sqrt();
        v.map(|axis| axis / length)
    }

    struct Axes {
        right: [f32; 3],
        up: [f32; 3],
        forward: [f32; 3],
    }

    impl Axes {
        fn of(view: View) -> Self {
            let forward = unit(sub(view.look, view.eye));
            let right = unit(cross(forward, [0.0, 0.0, 1.0]));
            Self {
                right,
                up: cross(right, forward),
                forward,
            }
        }
    }

    /// How bright the glass draws itself over what is behind it, its light
    /// at its alpha, the mean over its area.
    fn glare(
        shop: &Shop,
        faces: &[[([f32; 3], [f32; 3]); 3]],
        surface: &car_light::Surface,
        view: View,
    ) -> f32 {
        let (sin, cos) = view.turntable.to_radians().sin_cos();
        let axes = Axes::of(view);
        let car = car_light::Frame {
            forward: [cos, sin, 0.0],
            left: [-sin, cos, 0.0],
            up: [0.0, 0.0, 1.0],
        };
        let harmonic = car_light::car_harmonic_keys(
            &shop.lights,
            &car_light::Frame {
                forward: axes.forward,
                left: axes.right.map(|axis| -axis),
                up: axes.up,
            },
            &car,
            [0.0; 3],
            &[],
            &car_light::Scales::ORIGINAL,
        );
        let spot = garage_camera::CAR_SPOT;
        let model = [
            cos, sin, 0.0, 0.0, -sin, cos, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, spot[0], spot[1], LIFT,
            1.0,
        ];
        let eye = car_envmap::local_eye(&model, view.eye, true);
        let cube = car_envmap::ViewAxes::from_camera(axes.right, axes.up, axes.forward);
        let lookup = car_light::EnvLookup {
            environment: &shop.cube,
            turn: [car.forward, car.left, car.up].map(|axis| cube.to_cube(axis)),
            strength: 1.0,
        };
        let (mut sum, mut whole) = (0.0f32, 0.0f32);
        for face in faces {
            let normal = cross(sub(face[1].0, face[0].0), sub(face[2].0, face[0].0));
            let area = dot(normal, normal).sqrt();
            for (point, normal) in face {
                let (diffuse, added, alpha) = car_light::shade_reflecting(
                    &harmonic,
                    surface,
                    *normal,
                    unit(sub(eye, *point)),
                    car_light::LightMode::Full,
                    1.0,
                    Some(&lookup),
                );
                let colour: [f32; 3] =
                    std::array::from_fn(|k| (diffuse[k] + added[k]).clamp(0.0, 1.0));
                sum += area * alpha * dot(colour, [0.29, 0.54, 0.17]) / 3.0;
            }
            whole += area;
        }
        sum / whole.max(1e-6)
    }

    /// Every car's windshield, by its own glass and by the clearest: white
    /// in the original's view, dark in this one, whose camera stands under
    /// the lowest set's ceiling and shows the glass whole between the lists.
    #[test]
    fn no_windshield_is_white_over_its_decal() {
        let Some(shop) = shop() else {
            return;
        };
        let (_, clear, _) = glass("MIATA").expect("its glass");
        let mut cars = 0;
        for car in crate::car_body::UG1_CARS
            .iter()
            .chain(&crate::car_body::UG2_CARS)
            .chain(&crate::car_body::SUV_CARS)
        {
            let Some((faces, own, middle)) = glass(car) else {
                continue;
            };
            let class = shop_set::view_class(car);
            let base = garage_views::lookup(class, *car == "HUMMER", 53, None).expect("a view");
            let heading = base.turntable.to_radians();
            let view = windshield(base, garage_camera::place(middle, heading, LIFT));
            let white =
                |view: View| [&own, &clear].map(|surface| glare(&shop, &faces, surface, view));
            let (before, after) = (white(base), white(view));
            assert!(before[1] > 0.6, "{car}: {before:.2?}");
            assert!(
                after.iter().all(|white| *white < 0.33),
                "{car}: {after:.2?}"
            );
            assert!(view.eye[2] < 5.1, "{car}: {:.2?}", view.eye);
            // Its edges on the Vita's frame, rows from the top.
            let horizontal = (view.fov * 78.67 / 71.52).to_radians() * 0.5;
            let half = horizontal.tan() * 544.0 / 960.0;
            let axes = Axes::of(view);
            let rows = faces.iter().flatten().map(|(p, _)| {
                let d = sub(garage_camera::place(*p, heading, LIFT), view.eye);
                (1.0 - dot(d, axes.up) / dot(d, axes.forward) / half) * 272.0
            });
            let (top, foot) = rows.fold((f32::MAX, f32::MIN), |(top, foot), row| {
                (top.min(row), foot.max(row))
            });
            println!(
                "DECAL {car:<10} own {:.2} -> {:.2}, clear {:.2} -> {:.2}, rows {top:.0} to {foot:.0}",
                before[0], after[0], before[1], after[1]
            );
            assert!(
                top > 130.0 && foot < 460.0,
                "{car}: rows {top:.0} to {foot:.0}"
            );
            cars += 1;
        }
        assert!(cars >= 29, "{cars}");
    }
}
