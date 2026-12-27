//! A racer's strikes on the breakable props (items 45 and 160).
//!
//! In the original every live body meets them: the world's contact
//! (`0x5FFA50`) runs its broad phase (`0x5B23B0`) for each body awake
//! (`+0x19`) with no test of whose car it is, a standing prop met is given a
//! body (`0x5B31F0`, `0x5B1390`), and the car's share of the impulse
//! (`0x5A0B00`) asks for no role either. By mover:
//!
//! - **full physics** and **mellow** keep the car's own rigid body awake and
//!   moving (`0x5A5E20`, `0x5AFF60`), so both strike as the player's does;
//! - the **belt** carries a car over ground that is not loaded, whose
//!   sections have no props standing (`0x593980` refuses a body with no
//!   ground's grid under it): it strikes nothing;
//! - a car in its reset's ghost or with its race over passes through loose
//!   props and meets standing ones (`0x5AEEA0`, `0x5B5204`);
//! - a **network race** has no rule of its own (`0x5B41B0`, `0x5B0C30`,
//!   `0x5B23B0` ask nothing about it): another player's car is a mellow body
//!   on each console, striking that console's own props and keeping what it
//!   lost until its newer states blend it back (`0x5F8D40`).
//!
//! The port settles them on the main thread once the racers' frame has been
//! joined and the world's contact answered, in the racers' order, so the
//! helpers (`fork_join`) share nothing and change nothing. The player's
//! strikes are taken each physics step, a racer's once a frame, as the rest
//! of a racer's contacts are: each prop is met where in the frame the car
//! first touched it (`PropWorld::strike_over`), so a frame of 30 or 20 a
//! second drives through none.

use crate::car_hull::{transform, RigidBody};
use crate::chassis_contact::CarState;
use crate::props::{CarBody, CarResponse, PropWorld};

/// The racer's car as the props read one: its model's box (`low` to `high`,
/// about the model's origin) carried by its centre of gravity, with its
/// record's mass and yaw inertia (`+0x220`, `+0x230`), in kilograms.
pub fn car_body(state: &CarState, rigid: &RigidBody, (low, high): ([f32; 3], [f32; 3])) -> CarBody {
    let lever = transform(
        &state.rotation,
        std::array::from_fn(|k| 0.5 * (low[k] + high[k]) - rigid.cog[k]),
    );
    let ahead = [state.rotation[0], state.rotation[1]];
    let length = ahead[0].hypot(ahead[1]).max(1.0e-6);
    CarBody {
        centre: std::array::from_fn(|k| state.position[k] + lever[k]),
        forward: ahead.map(|lane| lane / length),
        half: std::array::from_fn(|k| 0.5 * (high[k] - low[k]).max(0.0)),
        velocity: [state.velocity[0], state.velocity[1]],
        vertical_speed: state.velocity[2],
        yaw_rate: state.omega[2],
        mass: rigid.mass * 1_000.0,
        yaw_inertia: rigid.tensor[10] * 1_000.0,
    }
}

/// The car's state after what its props gave it, `None` when they gave it
/// nothing.
pub fn answered(state: &CarState, response: &CarResponse) -> Option<CarState> {
    let given = response.delta_velocity != [0.0; 2]
        || response.delta_vertical_speed != 0.0
        || response.delta_yaw_rate != 0.0
        || response.push != [0.0; 2]
        || response.turn != 0.0;
    given.then(|| {
        let mut state = *state;
        for k in 0..2 {
            state.velocity[k] += response.delta_velocity[k];
            state.position[k] += response.push[k];
        }
        state.velocity[2] += response.delta_vertical_speed;
        state.omega[2] += response.delta_yaw_rate;
        if response.turn != 0.0 {
            state.turn(response.turn);
        }
        state
    })
}

/// One racer against the props about it after its `seconds` of motion,
/// `special` in its ghost or past its race: what it met, and its state after
/// when that moved it. `None` with no record's props in reach, which is
/// nearly every frame's answer.
pub fn strike(
    props: &mut PropWorld,
    state: &CarState,
    rigid: &RigidBody,
    bounds: ([f32; 3], [f32; 3]),
    seconds: f32,
    special: bool,
) -> Option<(CarResponse, Option<CarState>)> {
    let car = car_body(state, rigid, bounds);
    if !props.in_reach(&car) {
        return None;
    }
    let response = props.strike_over(&car, seconds, special);
    let after = answered(state, &response);
    Some((response, after))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::car_hull::IDENTITY;
    use crate::props::{PropState, POOL};
    use crate::smokeables::{CookedProp, PropModel};

    const BOUNDS: ([f32; 3], [f32; 3]) = ([-2.2, -0.9, 0.1], [2.2, 0.9, 1.3]);

    fn rigid() -> RigidBody {
        let mut tensor = IDENTITY;
        (tensor[0], tensor[5], tensor[10]) = (0.46, 2.25, 2.37);
        RigidBody {
            mass: 1.4,
            cog: [0.1, 0.0, 0.5],
            tensor,
            grounded_yaw: 1.0,
        }
    }

    /// Facing `heading`, its centre of gravity over `at`.
    fn driven(at: [f32; 2], heading: f32, speed: f32) -> CarState {
        let (sin, cos) = heading.sin_cos();
        CarState {
            position: [at[0], at[1], 0.5],
            rotation: crate::chassis_contact::rotation_matrix(heading, 0.0, 0.0),
            velocity: [cos * speed, sin * speed, 0.0],
            omega: [0.0; 3],
            heading,
            pitch: 0.0,
            roll: 0.0,
        }
    }

    /// A barrel's model (`ZCS_Barrel_A`'s numbers).
    fn barrel() -> PropModel {
        PropModel {
            key: 1,
            name: "ZCS_Barrel_A".into(),
            mass: 0.1,
            inertia: [0.0282, 0.0282, 0.022],
            centre_of_mass: [0.0, 0.0, 0.72],
            lifetime: 0.0,
            anchor: 0.0,
            restitution: 0.1,
            friction: 0.1,
            material: 0,
            surface: 0,
            torn_effect: 0,
            struck_effect: 0,
        }
    }

    fn at(x: f32, y: f32) -> CookedProp {
        CookedProp {
            model_key: 1,
            section: 0,
            instance: 0,
            origin: [x, y, 0.0],
            axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            local_min: [-0.35, -0.35, 0.0],
            local_max: [0.35, 0.35, 1.2],
        }
    }

    /// The box is the model's about its origin, wherever its centre of
    /// gravity is and whichever way it faces.
    #[test]
    fn the_box_turns_with_the_car() {
        let body = car_body(&driven([10.0, 20.0], 0.0, 30.0), &rigid(), BOUNDS);
        for (seen, wanted) in body.centre.into_iter().zip([9.9, 20.0, 0.7]) {
            assert!((seen - wanted).abs() < 1e-5, "{body:?}");
        }
        for (seen, wanted) in body.half.into_iter().zip([2.2, 0.9, 0.6]) {
            assert!((seen - wanted).abs() < 1e-5, "{body:?}");
        }
        assert_eq!((body.mass, body.velocity), (1_400.0, [30.0, 0.0]));
        assert_eq!(body.yaw_inertia, 2_370.0);
        let quarter = std::f32::consts::FRAC_PI_2;
        let body = car_body(&driven([10.0, 20.0], quarter, 30.0), &rigid(), BOUNDS);
        for (seen, wanted) in body.centre.into_iter().zip([10.0, 19.9, 0.7]) {
            assert!((seen - wanted).abs() < 1e-5, "{body:?}");
        }
        assert!((body.forward[1] - 1.0).abs() < 1e-5);
    }

    /// A racer takes a barrel out as the player does and pays for it, its
    /// spin with it when struck off centre; none is in reach a street away;
    /// in its ghost it passes the loose one and strikes the standing.
    #[test]
    fn a_racer_strikes_a_barrel() {
        let mut props = PropWorld::new(&[barrel()]);
        props.insert_record(3, &[at(12.3, 0.5), at(40.0, 0.0)]);
        let far = driven([0.0, 60.0], 0.0, 30.0);
        assert!(strike(&mut props, &far, &rigid(), BOUNDS, 0.0, false).is_none());
        let state = driven([10.0, 0.0], 0.0, 30.0);
        let (response, after) = strike(&mut props, &state, &rigid(), BOUNDS, 0.0, false).unwrap();
        assert_eq!(response.strikes.len(), 1);
        assert_eq!(
            (response.strikes[0].record, response.strikes[0].prop),
            (3, 0)
        );
        let after = after.unwrap();
        assert!((26.0..29.9).contains(&after.velocity[0]), "{after:?}");
        assert!(after.omega[2] > 0.0, "{after:?}");
        assert_eq!(after.position, state.position);
        assert!(matches!(
            props.prop(3, 0).unwrap().state,
            PropState::Loose(_)
        ));
        let state = driven([10.5, 0.0], 0.0, 30.0);
        let (response, after) = strike(&mut props, &state, &rigid(), BOUNDS, 0.0, true).unwrap();
        assert_eq!((response.ghost_overlaps, response.hits.len()), (1, 0));
        assert!(after.is_none());
        let state = driven([38.0, 0.0], 0.0, 30.0);
        let (response, _) = strike(&mut props, &state, &rigid(), BOUNDS, 0.0, true).unwrap();
        assert_eq!(response.strikes.len(), 1);
    }

    /// A loose prop knocked out of its record's box is still met where it
    /// lies, and a snapshot put back stands again where it stood.
    #[test]
    fn a_prop_is_met_where_it_lies() {
        let mut props = PropWorld::new(&[barrel()]);
        props.insert_record(3, &[at(12.3, 0.0)]);
        let whole = props.checkpoint();
        let state = driven([10.0, 0.0], 0.0, 40.0);
        strike(&mut props, &state, &rigid(), BOUNDS, 0.0, false).unwrap();
        for _ in 0..1200 {
            props.step(1.0 / 120.0, &mut |_, _| Some(0.0));
        }
        let lies = props.prop(3, 0).unwrap().bounds().0;
        assert!(lies[0] > 20.0, "{lies:?}");
        let there = driven([lies[0] - 2.3, lies[1]], 0.0, 20.0);
        let (response, after) = strike(&mut props, &there, &rigid(), BOUNDS, 0.0, false).unwrap();
        assert_eq!((response.strikes.len(), response.hits.len()), (0, 1));
        assert!(after.is_some());
        props.restore(&whole);
        let (response, _) = strike(&mut props, &state, &rigid(), BOUNDS, 0.0, false).unwrap();
        assert_eq!(response.strikes.len(), 1);
    }

    /// A car past a barrel at every frame rate and speed: the barrel is
    /// struck whatever the frame, by the face it was met with, and the car
    /// loses as much as at 120 a second.
    #[test]
    fn a_frames_length_drives_through_no_barrel() {
        let mut lost_at = Vec::new();
        for fps in [120.0f32, 60.0, 30.0, 20.0] {
            let dt = 1.0 / fps;
            let mut row = String::new();
            for speed in [15.0f32, 30.0, 45.0, 60.0] {
                let (mut passes, mut stands, mut lost) = (0, 0, 0.0f32);
                for sideways in [0.0f32, 1.0] {
                    for place in 0..21 {
                        for phase in 0..5 {
                            let off = place as f32 * 0.1 - 1.0;
                            let mut props = PropWorld::new(&[barrel()]);
                            props.insert_record(3, &[at(20.0, off)]);
                            let first = phase as f32 * 0.2 * speed * dt;
                            let mut state = driven([first, 0.0], 0.0, speed);
                            state.velocity[1] = sideways;
                            state.position[1] = -sideways * (20.0 - first) / speed;
                            while state.position[0] < 24.0 {
                                for k in 0..3 {
                                    state.position[k] += state.velocity[k] * dt;
                                }
                                state.turn(state.omega[2] * dt);
                                let steps = (dt * 120.0).round() as usize;
                                for _ in 0..steps {
                                    props.step(dt / steps as f32, &mut |_, _| Some(0.0));
                                }
                                let met = strike(&mut props, &state, &rigid(), BOUNDS, dt, false);
                                if let Some((_, Some(after))) = met {
                                    state = after;
                                }
                            }
                            passes += 1;
                            stands +=
                                usize::from(props.prop(3, 0).unwrap().state == PropState::Standing);
                            lost += speed - state.velocity[0].hypot(state.velocity[1]);
                        }
                    }
                }
                let lost = lost / passes as f32;
                row += &format!("  {speed} m/s: {stands} of {passes} stand, {lost:.1} m/s lost;");
                lost_at.push((fps, speed, stands, lost));
            }
            println!("{fps} a second:{row}");
        }
        for (k, &(fps, speed, stands, lost)) in lost_at.iter().enumerate() {
            assert_eq!(stands, 0, "{fps} a second at {speed} m/s");
            let whole = lost_at[k % 4].3;
            assert!(
                (lost - whole).abs() < 0.1 * whole,
                "{fps} a second at {speed} m/s loses {lost}, not {whole}"
            );
        }
    }

    /// What seven racers' broad phase costs over a hundred props in twenty
    /// records (more than a place in the city has resident), printed.
    #[test]
    fn the_broad_phase_is_cheap() {
        let mut props = PropWorld::new(&[barrel()]);
        for record in 0..20 {
            let cooked: Vec<_> = (0..5)
                .map(|k| at(record as f32 * 60.0 + k as f32 * 8.0, 40.0))
                .collect();
            props.insert_record(record, &cooked);
        }
        let (rigid, frames) = (rigid(), 20_000);
        let time = |props: &mut PropWorld, y: f32| {
            let started = std::time::Instant::now();
            let mut met = 0;
            for frame in 0..frames {
                for racer in 0..7 {
                    let state = driven([(frame % 1200) as f32 + racer as f32, y], 0.0, 30.0);
                    met += usize::from(
                        strike(props, &state, &rigid, BOUNDS, 1.0 / 30.0, true).is_some(),
                    );
                }
            }
            (
                started.elapsed().as_secs_f64() * 1e6 / f64::from(frames),
                met,
            )
        };
        let (clear, none) = time(&mut props, 0.0);
        assert_eq!(none, 0);
        let (beside, met) = time(&mut props, 37.5);
        assert!(met > 0 && props.loose() <= POOL);
        println!("seven racers a frame: {clear:.2} us clear of props, {beside:.2} us beside them");
        assert!(clear < 200.0);
    }
}
