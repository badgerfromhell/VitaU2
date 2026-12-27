//! The route ahead of the player, for the Jump Camera (item 56, research note
//! N9: `5F1EE0`'s recorded route, `0x41EA60`'s clone and the factory's
//! candidate points, `jump_cam::World::route`).
//!
//! The original's human controller keeps a collection of R4 route elements
//! about its car and the jump camera reads it (`0x5F1EE0`: the controller's
//! `virtual24`, `0x418560`, its collection `K+0x68`): the first element at or
//! ahead of the car (`0x4198C0(car + 0x60, 1, lane, 0, 0)`, the lane
//! `virtual1C`, `0x4116A0` of the node, 0 for the human's), then the elements
//! on from it, each with its distance along the route (`+54`), its
//! transverse ends at the road's two edges (`0x4122C0`) and the camera's
//! candidate points two metres outside those edges. The port's controller is
//! the player's tracker (`player_tracker`, `K+0x68` its
//! `route.collection`): [`collection_elements`] reads it. Its elements stand
//! about 8 m apart, a route node subdivided and the connections bridged, so
//! the scan's 75 m takes five of them nearly everywhere.
//!
//! [`RoadRoute`] walks the route file's own nodes instead, one element a
//! node, stopping where the segment does (`ai_route::acquire` for the nearest
//! node a human takes, flags `0x8000000`; each node's left and right widths,
//! `+14`, `+16`, 1/256 m, across its direction). Its nodes stand up to 50 m
//! apart, so the scan refused most of Bayview's roads (runs 0287 to 0336:
//! every heavy hit on traffic away from two corners). It is kept only for a
//! car no tracker follows (a drag's player, whose controller is kind 2).
//!
//! Ours, flagged for the device: the edges as the node's widths across the
//! element's own axis, and which side is A.

use crate::ai_collection::{Element, Network};
use crate::ai_planner::geometry;
use crate::ai_route::{acquire, locate_elements, search_mask, travel, SearchCar};
use crate::jump_cam::RouteElement;

/// How far the walk reaches, metres: past the 75 a start needs, with room
/// for the camera's far point.
pub const REACH: f32 = 160.0;
/// How many elements at most.
pub const MAX_ELEMENTS: usize = 64;
/// The candidates stand this far outside the road's edges (the factory's
/// `-2` and `+2`).
pub const OUTSIDE: f32 = 2.0;

type V3 = [f32; 3];

/// The tracker's collection as the camera reads it (`0x5F1EE0`): from the
/// first element at or ahead of `car` on lane 0 (`0x4198C0`, flag 1, from
/// 0) to the collection's end; `None` when no element is (an empty
/// collection, or the car past its last) or fewer than two remain.
pub fn collection_elements(elements: &[Element], car: V3) -> Option<Vec<RouteElement>> {
    let found = locate_elements(elements, 0, car, 1, 0.0, 0);
    let first = usize::try_from(found.index).ok()?;
    let out: Vec<RouteElement> = elements
        .get(first..)?
        .iter()
        .take(MAX_ELEMENTS)
        .map(element)
        .collect();
    (out.len() >= 2).then_some(out)
}

/// One collection element: its coordinate, its road's edges across its own
/// axis (`0x4122C0` at the element's point, the node's centre line, its
/// widths swapped on a reversed element) and the candidates beyond them.
fn element(e: &Element) -> RouteElement {
    let (mut left, mut right) = (
        f32::from(e.node.widths[0]) / 256.0,
        f32::from(e.node.widths[1]) / 256.0,
    );
    if e.reverse {
        std::mem::swap(&mut left, &mut right);
    }
    let point = |lateral: f32| -> V3 {
        geometry(
            &e.node,
            e.along,
            lateral,
            -1,
            0.0,
            e.reverse,
            e.previous.as_ref(),
        )
        .point
    };
    let (a, b) = (point(-left), point(right));
    RouteElement {
        distance: e.coord,
        section: ([a[0], a[1]], [b[0], b[1]]),
        side_a: point(-left - OUTSIDE),
        side_b: point(right + OUTSIDE),
    }
}

/// A route file's network, and its segments' ids in order.
pub struct RoadRoute<'a> {
    pub network: &'a Network,
    pub order: Vec<i32>,
}

impl<'a> RoadRoute<'a> {
    pub fn new(network: &'a Network) -> Self {
        Self {
            network,
            order: network.keys().copied().collect(),
        }
    }

    /// The elements ahead of a car going `velocity` (XY) with `heading` (a
    /// unit XY vector) at `position`: the nearest node first.
    pub fn elements(
        &self,
        position: V3,
        velocity: [f32; 2],
        heading: [f32; 2],
        speed: f32,
    ) -> Option<Vec<RouteElement>> {
        let car = SearchCar {
            position,
            coord: 0.0,
            velocity,
            heading,
            speed,
        };
        let (id, start) = acquire(
            self.network,
            &self.order,
            &car,
            1,
            true,
            search_mask(true, None),
            true,
        )?;
        let segment = self.network.get(&id)?;
        let start = usize::try_from(start).ok()?;
        let toward = travel(self.network, (id, start as i32), true)?;
        let along = if f64::from(velocity[0]) * f64::from(toward[0])
            + f64::from(velocity[1]) * f64::from(toward[1])
            != 0.0
        {
            velocity[0] * toward[0] + velocity[1] * toward[1]
        } else {
            heading[0] * toward[0] + heading[1] * toward[1]
        };
        let forward = along >= 0.0;
        let mut out = Vec::new();
        let mut distance = 0.0f32;
        let mut index = start as i64;
        while out.len() < MAX_ELEMENTS && distance <= REACH {
            let Some(node) = usize::try_from(index)
                .ok()
                .and_then(|i| segment.nodes.get(i))
            else {
                break;
            };
            let Some(direction) = travel(self.network, (id, index as i32), forward) else {
                break;
            };
            let length = f64::from(direction[0]).hypot(f64::from(direction[1])) as f32;
            if length <= 0.0 {
                break;
            }
            let tangent = [direction[0] / length, direction[1] / length];
            // To the right of the way the car goes.
            let right = [tangent[1], -tangent[0]];
            let (left_width, right_width) = if forward {
                (node.widths[0], node.widths[1])
            } else {
                (node.widths[1], node.widths[0])
            };
            let (left_width, right_width) = (
                f32::from(left_width) / 256.0,
                f32::from(right_width) / 256.0,
            );
            let z = f32::from(node.height) * 0.125;
            let point = |lateral: f32| -> V3 {
                [
                    node.xy[0] + right[0] * lateral,
                    node.xy[1] + right[1] * lateral,
                    z,
                ]
            };
            let left_edge = point(-left_width);
            let right_edge = point(right_width);
            out.push(RouteElement {
                distance,
                section: ([left_edge[0], left_edge[1]], [right_edge[0], right_edge[1]]),
                side_a: point(-left_width - OUTSIDE),
                side_b: point(right_width + OUTSIDE),
            });
            // On to the next node: its length is the step ahead, the
            // previous node's the step back.
            let step_node = if forward {
                node
            } else {
                match usize::try_from(index - 1)
                    .ok()
                    .and_then(|i| segment.nodes.get(i))
                {
                    Some(previous) => previous,
                    None => break,
                }
            };
            distance += f32::from(step_node.length) / 256.0;
            index += if forward { 1 } else { -1 };
        }
        (out.len() >= 2).then_some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai_planner::Node;
    use crate::ai_route::parse_route_file;
    use std::collections::BTreeMap;

    fn straight(count: usize) -> Network {
        let mut nodes = Vec::new();
        for i in 0..count {
            nodes.push(Node {
                xy: [i as f32 * 20.0, 0.0],
                // Flag `0x8000000` of the search mask is the node bit
                // `0x400` here.
                flags: 0x0800_0000,
                length: 20 * 256,
                height: 0,
                widths: [10 * 256, 10 * 256],
                direction: [(1.0 / crate::ai_planner::scale()) as i16, 0],
                ..Node::default()
            });
        }
        let segment = crate::ai_collection::Segment {
            nodes,
            ..Default::default()
        };
        BTreeMap::from([(7, segment)])
    }

    #[test]
    fn a_straight_road_gives_its_elements_ahead_with_the_edges_and_the_sides() {
        let network = straight(30);
        let route = RoadRoute::new(&network);
        let elements = route
            .elements([100.0, 1.0, 0.0], [30.0, 0.0], [1.0, 0.0], 30.0)
            .expect("the synthetic road is found");
        assert!(elements.len() >= 5);
        assert_eq!(elements[0].distance, 0.0);
        assert!((elements[1].distance - 20.0).abs() < 1e-3);
        // The edges are the widths across the way: 10 m each side.
        let (a, b) = elements[0].section;
        assert!((a[1].abs() - 10.0).abs() < 1e-3 && (b[1].abs() - 10.0).abs() < 1e-3);
        assert!(a[1] * b[1] < 0.0);
        // The candidates two metres outside them, on opposite sides.
        assert!((elements[0].side_a[1].abs() - 12.0).abs() < 1e-3);
        assert!(elements[0].side_a[1] * elements[0].side_b[1] < 0.0);
        // The elements run on in the car's direction.
        assert!(elements[4].section.0[0] > elements[0].section.0[0]);
    }

    /// A straight collection along +X, an element every 8 m over 40 m
    /// nodes, the road 10 m each side.
    fn collection(reverse: bool) -> Vec<Element> {
        let node = |x: f32| Node {
            xy: [x, 0.0],
            flags: 0x0800_0000,
            length: 40 * 256,
            height: 16,
            widths: [10 * 256, 6 * 256],
            direction: [(1.0 / crate::ai_planner::geometry_scale()) as i16, 0],
            ..Node::default()
        };
        (0..20)
            .map(|k| {
                let coord = k as f32 * 8.0;
                let base = (coord / 40.0).floor() * 40.0;
                Element::new(node(base), coord, coord - base, reverse, 7, k, [0.0; 5], -1)
            })
            .collect()
    }

    #[test]
    fn the_collection_is_read_from_the_first_element_ahead_of_the_car() {
        let elements = collection(false);
        // The car 20 m along: the element at 24 m is the first not behind.
        let route = collection_elements(&elements, [20.0, 1.0, 2.0]).unwrap();
        assert_eq!(route.len(), 17);
        assert_eq!(route[0].distance, 24.0);
        // Its point, with the road's edges across: 10 m left, 6 m right
        // (the axis's right is -Y going +X).
        let (a, b) = route[0].section;
        assert!((a[0] - 24.0).abs() < 1e-3 && (a[1] - 10.0).abs() < 1e-3);
        assert!((b[0] - 24.0).abs() < 1e-3 && (b[1] + 6.0).abs() < 1e-3);
        assert!((route[0].side_a[1] - 12.0).abs() < 1e-3);
        assert!((route[0].side_b[1] + 8.0).abs() < 1e-3);
        assert!((route[0].side_a[2] - 2.0).abs() < 1e-3);
        // The scan's 75 m takes ten elements from it.
        let distances: Vec<f32> = route.iter().map(|e| e.distance).collect();
        let segment = crate::jump_trigger::recorded_segment(&distances, 0, false);
        assert!(segment.ok);
        assert_eq!(segment.end, 10);
        // Past the last element, nothing; none at all, nothing.
        assert!(collection_elements(&elements, [200.0, 0.0, 2.0]).is_none());
        assert!(collection_elements(&[], [20.0, 0.0, 2.0]).is_none());
    }

    #[test]
    fn a_reversed_element_swaps_the_widths() {
        let elements = collection(true);
        let e = element(&elements[0]);
        // Going -X (the previous node's direction negated, none: its own),
        // the left is -Y: the right width (6 m) on the left.
        let (a, b) = e.section;
        assert!((a[1] + 6.0).abs() < 1e-3, "{a:?}");
        assert!((b[1] - 10.0).abs() < 1e-3, "{b:?}");
    }

    /// Run 0334's hit on traffic 5 (240.514 s, 687 -543, going about
    /// -23 -50 m/s) and run 0324's (677.865 s, 1040 22): the route file's
    /// nodes there are too far apart for the scan (four and three before
    /// 75 m), and the tracker's collection, which the original reads, holds
    /// it.
    #[test]
    fn the_trackers_collection_holds_the_scan_where_the_nodes_do_not() {
        use crate::player_tracker::{Race, Tracker, TrackerCar, TrackerWorld};
        let Ok(bytes) = std::fs::read("../nfsu2/TRACKS/ROUTESL4RA/RoutesFreeRoam.bin") else {
            return;
        };
        let file = parse_route_file(&bytes).unwrap();
        let order: Vec<i32> = file.network.keys().copied().collect();
        let tuning = crate::ai_racer::collection_tuning(
            0,
            false,
            crate::ai_planner::Curve {
                min: 0.0,
                reciprocal: 0.01,
                values: vec![3.0, 3.0],
            },
        );
        let world = TrackerWorld {
            network: &file.network,
            order: &order,
            index: None,
            intersections: &file.intersections,
            endpoints: &file.endpoints,
            stacks: &file.stacks,
            collection: &tuning,
            modes: crate::ai_route::RaceModes::default(),
            race: Race::default(),
        };
        let walk = RoadRoute::new(&file.network);
        for (p, v) in [
            ([688.246, -540.264, 11.584], [-23.0f32, -49.9f32]),
            ([1039.616, 22.166, 29.63], [-48.2, 27.4]),
        ] {
            let speed = v[0].hypot(v[1]);
            let heading = [v[0] / speed, v[1] / speed];
            let car = |q: [f32; 3]| TrackerCar {
                position: q,
                velocity: [v[0], v[1], 0.0],
                accel: [0.0; 3],
                heading,
                heading_word: crate::ai_planner::heading16(heading[0], heading[1]),
                forward_speed: speed,
                speed,
                half_width: 0.9,
                coord: 0.0,
            };
            let nodes: Vec<f32> = walk
                .elements(p, v, heading, speed)
                .iter()
                .flatten()
                .map(|e| e.distance)
                .collect();
            assert!(!crate::jump_trigger::recorded_segment(&nodes, 0, false).ok);
            // Two seconds of approach, as the runtime updates it.
            let start = [p[0] - v[0] * 2.0, p[1] - v[1] * 2.0, p[2]];
            let mut tracker = Tracker::new(&world, &car(start));
            for k in 0..=60 {
                let t = k as f32 / 30.0;
                tracker.update(
                    &world,
                    &car([start[0] + v[0] * t, start[1] + v[1] * t, p[2]]),
                    1.0 / 30.0,
                );
            }
            let route = collection_elements(&tracker.route.collection.elements, p)
                .expect("the tracker's collection ahead of the car");
            let distances: Vec<f32> = route.iter().map(|e| e.distance).collect();
            assert!(crate::jump_trigger::recorded_segment(&distances, 0, false).ok);
            // Its edges straddle the car's road.
            assert!(route.iter().all(|e| e.section.0 != e.section.1));
        }
    }

    #[test]
    fn the_real_free_roam_routes_give_a_road_to_jump_from() {
        let path = "../nfsu2/TRACKS/ROUTESL4RA/RoutesFreeRoam.bin";
        let Ok(bytes) = std::fs::read(path) else {
            return;
        };
        let file = parse_route_file(&bytes).expect("the free roam routes");
        let route = RoadRoute::new(&file.network);
        // Stand on the first flagged node of some segment, heading along it.
        let mut found = 0;
        for (id, segment) in &file.network {
            let Some(k) = segment
                .nodes
                .iter()
                .position(|n| n.flags & 0x0800_0000 != 0)
            else {
                continue;
            };
            let node = &segment.nodes[k];
            let Some(direction) = travel(&file.network, (*id, k as i32), true) else {
                continue;
            };
            let length = direction[0].hypot(direction[1]);
            if length <= 0.0 {
                continue;
            }
            let heading = [direction[0] / length, direction[1] / length];
            let position = [node.xy[0], node.xy[1], f32::from(node.height) * 0.125];
            let velocity = [heading[0] * 30.0, heading[1] * 30.0];
            if let Some(elements) = route.elements(position, velocity, heading, 30.0) {
                found += 1;
                assert!(elements.len() >= 2 && elements.len() <= MAX_ELEMENTS);
                for pair in elements.windows(2) {
                    assert!(pair[1].distance >= pair[0].distance);
                }
                for e in &elements {
                    assert!(e.section.0 != e.section.1, "a road has a width");
                }
            }
            if found >= 20 {
                break;
            }
        }
        assert!(found > 0, "no segment of the real routes gave a road");
    }
}
