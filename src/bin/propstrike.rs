//! What does a hit on each breakable prop cost the car, and where does the
//! prop go?
//!
//! For every prop model a spawner uses, places one where its first spawner
//! puts it (the spawner's matrix, and its world box brought into the model's
//! frame as the prop's extent), then drives a 1,250 kg car-sized box into it
//! head-on at 36, 72 and 108 km/h on flat ground, with `props` answering as
//! the runtime's does. Prints what the first contact and the next second
//! take off the car, how fast the prop leaves, and where it lies after five
//! seconds.
//!
//! Usage:
//!   propstrike <L4RA.BUN> <STREAML4RA.BUN>

#![allow(dead_code)]

#[path = "../props.rs"]
mod props;
#[path = "../scenery_groups.rs"]
mod scenery_groups;
#[path = "../smokeables.rs"]
mod smokeables;
#[path = "../vecmath.rs"]
mod vecmath;

use std::collections::BTreeMap;
use std::env;
use std::fs;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    if args.len() != 2 {
        return Err("Usage: propstrike <L4RA.BUN> <STREAML4RA.BUN>".into());
    }
    let l4ra = fs::read(&args[0])?;
    let stream = fs::read(&args[1])?;
    let models = smokeables::parse_models(&l4ra)?;
    let spawners = smokeables::parse_spawners(&stream);
    let mut first = BTreeMap::<u32, (smokeables::Spawner, usize)>::new();
    for (_, spawner) in &spawners {
        first
            .entry(spawner.model_key)
            .or_insert_with(|| (spawner.clone(), 0))
            .1 += 1;
    }

    println!(
        "{:26} {:>4} {:>6} {:>6}  {:>9} {:>9} {:>9} {:>8}  {}",
        "model", "n", "kg", "km/h", "first", "1 s", "leaves", "lies", "notes"
    );
    for model in &models {
        let Some((spawner, count)) = first.get(&model.key) else {
            continue;
        };
        let cooked = placed(spawner);
        for speed_kmh in [36.0f32, 72.0, 108.0] {
            let mut world = props::PropWorld::new(&models);
            world.insert_record(0, std::slice::from_ref(&cooked));
            let (ground, target) = (cooked.origin[2], centre_of(&cooked));
            let speed = speed_kmh / 3.6;
            // Head-on along x, the car's front face 0.1 m short of the prop.
            let near_x = corners_of(&cooked)
                .iter()
                .map(|corner| corner[0])
                .fold(f32::INFINITY, f32::min);
            let mut car = props::CarBody {
                centre: [near_x - 0.1 - 2.2, target[1], ground + 0.75],
                forward: [1.0, 0.0],
                half: [2.2, 0.85, 0.6],
                velocity: [speed, 0.0],
                vertical_speed: 0.0,
                yaw_rate: 0.0,
                mass: 1_250.0,
                yaw_inertia: 1_250.0 * (4.4f32.powi(2) + 1.7f32.powi(2)) / 12.0,
            };
            let mut flat = |_: [f32; 2], _: f32| Some(ground);
            let mut first_contact = None::<f32>;
            let mut notes = Vec::new();
            let mut leaves = 0.0f32;
            for step in 0..600 {
                if step < 120 {
                    car.centre[0] += car.velocity[0] / 120.0;
                    car.centre[1] += car.velocity[1] / 120.0;
                    let response = world.strike_over(&car, 0.0, false);
                    car.velocity[0] += response.delta_velocity[0];
                    car.velocity[1] += response.delta_velocity[1];
                    car.centre[0] += response.push[0];
                    car.centre[1] += response.push[1];
                    if response.held > 0 && !notes.contains(&"held") {
                        notes.push("held");
                    }
                    for strike in &response.strikes {
                        first_contact.get_or_insert(strike.car_delta_v * 3.6);
                        if strike.came_loose {
                            notes.push("anchor gave");
                        }
                        if strike.vanished {
                            notes.push("vanished");
                        }
                    }
                }
                world.step(1.0 / 120.0, &mut flat);
                if let Some(props::PropState::Loose(body)) = world.prop(0, 0).map(|prop| prop.state)
                {
                    let speed = body.velocity[0].hypot(body.velocity[1]);
                    if step < 12 {
                        leaves = leaves.max(speed);
                    }
                }
            }
            let lies = match world.prop(0, 0).map(|prop| prop.state) {
                Some(props::PropState::Loose(body)) => {
                    if !body.asleep {
                        notes.push("moving");
                    }
                    format!(
                        "{:.1} m",
                        (body.centre[0] - target[0]).hypot(body.centre[1] - target[1])
                    )
                }
                Some(props::PropState::Standing) => "standing".to_string(),
                _ => "gone".to_string(),
            };
            println!(
                "{:26} {:>4} {:>6.0} {:>6.0}  {:>9} {:>9} {:>9} {:>8}  {}",
                model.name,
                count,
                model.mass * 1000.0,
                speed_kmh,
                first_contact.map_or("-".to_string(), |lost| format!("-{lost:.1}")),
                format!("-{:.1}", (speed - car.velocity[0]) * 3.6),
                format!("{:.0}", leaves * 3.6),
                lies,
                notes.join(", ")
            );
        }
    }
    println!("first and 1 s: km/h off the car; leaves: the prop's km/h in its first 0.1 s");
    Ok(())
}

/// The prop the cook would emit for this spawner, its extent the spawner's
/// world box brought into the model's frame.
fn placed(spawner: &smokeables::Spawner) -> smokeables::CookedProp {
    let axes = [
        [
            spawner.matrix[0][0],
            spawner.matrix[0][1],
            spawner.matrix[0][2],
        ],
        [
            spawner.matrix[1][0],
            spawner.matrix[1][1],
            spawner.matrix[1][2],
        ],
        [
            spawner.matrix[2][0],
            spawner.matrix[2][1],
            spawner.matrix[2][2],
        ],
    ];
    let origin = [
        spawner.matrix[3][0],
        spawner.matrix[3][1],
        spawner.matrix[3][2],
    ];
    let mut prop = smokeables::CookedProp {
        model_key: spawner.model_key,
        section: 0,
        instance: 0,
        origin,
        axes,
        local_min: [f32::INFINITY; 3],
        local_max: [f32::NEG_INFINITY; 3],
    };
    for index in 0..8 {
        let corner = [
            if index & 1 == 0 {
                spawner.aabb_min[0]
            } else {
                spawner.aabb_max[0]
            },
            if index & 2 == 0 {
                spawner.aabb_min[1]
            } else {
                spawner.aabb_max[1]
            },
            if index & 4 == 0 {
                spawner.aabb_min[2]
            } else {
                spawner.aabb_max[2]
            },
        ];
        let local = prop.local(corner);
        for axis in 0..3 {
            prop.local_min[axis] = prop.local_min[axis].min(local[axis]);
            prop.local_max[axis] = prop.local_max[axis].max(local[axis]);
        }
    }
    prop
}

fn corners_of(prop: &smokeables::CookedProp) -> [[f32; 3]; 8] {
    std::array::from_fn(|index| {
        let local = [
            if index & 1 == 0 {
                prop.local_min[0]
            } else {
                prop.local_max[0]
            },
            if index & 2 == 0 {
                prop.local_min[1]
            } else {
                prop.local_max[1]
            },
            if index & 4 == 0 {
                prop.local_min[2]
            } else {
                prop.local_max[2]
            },
        ];
        std::array::from_fn(|axis| {
            prop.origin[axis]
                + local[0] * prop.axes[0][axis]
                + local[1] * prop.axes[1][axis]
                + local[2] * prop.axes[2][axis]
        })
    })
}

fn centre_of(prop: &smokeables::CookedProp) -> [f32; 3] {
    let corners = corners_of(prop);
    std::array::from_fn(|axis| corners.iter().map(|corner| corner[axis]).sum::<f32>() / 8.0)
}
