//! What the Jump Camera reads of the port's world (item 56, research note N9:
//! `jump_cam::World`): the ground, the road ahead, an obstruction between
//! the car and the eye and the race's progress.
//!
//! - **The ground** (ours for the settled collision lookup `0x5E7E70`): the
//!   drive surface nearest the asked point's own height, its normal from the
//!   surface a metre along each axis; no surface counts as ground at the
//!   point itself (so a gap is not a jump).
//! - **The road** (`jump_route`): the player's tracker's collection ahead of
//!   the car (`0x5F1EE0`); the free roam route file's nodes only where no
//!   tracker runs.
//! - **An obstruction** (ours, short of the settled ray `0x5E7ED0`): the
//!   terrain between the car and the eye rising above the line of sight.
//!   Buildings are not tested.
//! - **The progress**: the race route's share of the car (`+0x8F8`), 0 off
//!   any route.

use crate::ai_collection::Element;
use crate::ai_route::RouteFile;
use crate::jump_cam::{CarState, RouteElement, World};
use crate::jump_route::{collection_elements, RoadRoute};
use crate::jump_trigger::Terrain;

/// A drive surface lookup: x, y and the height to be nearest to.
pub type Height<'a> = &'a dyn Fn(f32, f32, f32) -> Option<f32>;

pub struct Ground<'a> {
    pub height: Height<'a>,
}

impl Terrain for Ground<'_> {
    fn at(&self, p: [f32; 3]) -> (f64, [f32; 3]) {
        let Some(h) = (self.height)(p[0], p[1], p[2]) else {
            return (f64::from(p[2]), [0.0, 0.0, 1.0]);
        };
        let along_x = (self.height)(p[0] + 1.0, p[1], h).unwrap_or(h) - h;
        let along_y = (self.height)(p[0], p[1] + 1.0, h).unwrap_or(h) - h;
        let length = (along_x * along_x + along_y * along_y + 1.0).sqrt();
        (
            f64::from(h),
            [-along_x / length, -along_y / length, 1.0 / length],
        )
    }
}

/// The world the camera is stepped in.
pub struct Roads<'a> {
    pub ground: Ground<'a>,
    /// The player's tracker's collection (`K+0x68`), when a tracker runs.
    pub collection: Option<&'a [Element]>,
    pub routes: Option<&'a RouteFile>,
    pub progress: f32,
}

impl World for Roads<'_> {
    fn terrain(&self) -> &dyn Terrain {
        &self.ground
    }

    fn route(&self, car: &CarState) -> Option<Vec<RouteElement>> {
        if let Some(elements) = self.collection {
            return collection_elements(elements, car.position);
        }
        let route = RoadRoute::new(&self.routes?.network);
        let velocity = [car.velocity[0], car.velocity[1]];
        let along = velocity[0].hypot(velocity[1]);
        let heading = if along > 0.1 {
            [velocity[0] / along, velocity[1] / along]
        } else {
            [1.0, 0.0]
        };
        route.elements(car.position, velocity, heading, car.speed)
    }

    fn blocked(&self, from: [f32; 3], to: [f32; 3]) -> bool {
        (1..8).any(|k| {
            let t = k as f32 / 8.0;
            let p = [
                from[0] + (to[0] - from[0]) * t,
                from[1] + (to[1] - from[1]) * t,
                from[2] + (to[2] - from[2]) * t,
            ];
            (self.ground.height)(p[0], p[1], p[2]).is_some_and(|h| h > p[2] + 0.5)
        })
    }

    fn progress(&self) -> f32 {
        self.progress
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slope_gives_its_normal_and_a_gap_gives_the_point_itself() {
        let slope = |x: f32, _: f32, _: f32| Some(0.5 * x);
        let ground = Ground { height: &slope };
        let (h, n) = ground.at([4.0, 0.0, 3.0]);
        assert!((h - 2.0).abs() < 1e-6);
        let length = (0.25f32 + 1.0).sqrt();
        assert!((n[0] + 0.5 / length).abs() < 1e-6 && (n[2] - 1.0 / length).abs() < 1e-6);
        let none = |_: f32, _: f32, _: f32| None;
        let gap = Ground { height: &none };
        assert_eq!(gap.at([1.0, 2.0, 7.0]), (7.0, [0.0, 0.0, 1.0]));
    }

    #[test]
    fn a_trackers_collection_is_the_road_and_an_empty_one_is_none() {
        let flat = |_: f32, _: f32, _: f32| Some(0.0);
        let car = CarState {
            position: [0.0; 3],
            velocity: [10.0, 0.0, 0.0],
            speed: 10.0,
            contacts: 4,
            support_origin: [0.0; 3],
            geometry: crate::jump_trigger::Geometry {
                rolling_a: 0.0,
                rolling_b: 0.0,
                mass: 1.0,
            },
        };
        let world = Roads {
            ground: Ground { height: &flat },
            collection: Some(&[]),
            routes: None,
            progress: 0.0,
        };
        assert!(world.route(&car).is_none());
    }

    #[test]
    fn a_hill_between_the_car_and_the_eye_blocks_it() {
        // A ridge at x = 10 to 20, 5 m high.
        let ridge =
            |x: f32, _: f32, _: f32| Some(if (10.0..20.0).contains(&x) { 5.0 } else { 0.0 });
        let world = Roads {
            ground: Ground { height: &ridge },
            collection: None,
            routes: None,
            progress: 0.25,
        };
        assert!(world.blocked([0.0, 0.0, 1.0], [30.0, 0.0, 1.0]));
        assert!(!world.blocked([0.0, 0.0, 1.0], [8.0, 0.0, 1.0]));
        assert!(!world.blocked([0.0, 0.0, 9.0], [30.0, 0.0, 9.0]));
        assert_eq!(world.progress(), 0.25);
        // No route file, no road.
        let car = CarState {
            position: [0.0; 3],
            velocity: [10.0, 0.0, 0.0],
            speed: 10.0,
            contacts: 0,
            support_origin: [0.0; 3],
            geometry: crate::jump_trigger::Geometry {
                rolling_a: 0.0,
                rolling_b: 0.0,
                mass: 1.0,
            },
        };
        assert!(world.route(&car).is_none());
    }
}
