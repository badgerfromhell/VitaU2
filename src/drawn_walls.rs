//! Who meets the port's drawn walls (ours). The runtime collides with the
//! original's polygons (`0x34134`) and, beside them, with walls the cook
//! builds from the visible structures (buildings, rails, props) the
//! original's polygons do not cover (encyclopedia 36.7, "A port's two
//! colliders"): a triangle with `body_collision` and no `original_collision`.
//! The original's hull never meets them (`0x5AFBA0` searches the track's
//! polygons alone), and a car past the edge of every polygon is reset by
//! the original (`0x604740`, `no_ground`).
//!
//! The Author's ruling (2026-12-10): the drawn walls go where it is better
//! and loses nothing. The player's sweep over all 239 career routes on the
//! original's walls alone met 0 resets, 0 sinks and 0 throws; with the
//! drawn walls, 206 resets, all at one drawn object. The racers kept them
//! until their lines stayed on the polygons (item 180: about 1,375
//! no-ground resets without them, `racer_sweep`'s `SWEEP_ORIGINAL_ONLY`).
//! On 2026-12-11 those resets were the sweep's racers on the files' own
//! route speeds (973 to 248) and the original's fences, which no racer met
//! since `2d343c7` (`chassis_contact::Polygon::collect`, 248 to 2): on the
//! original's polygons alone 2 resets and 711 of 712 finished, against 7
//! and 706 with the drawn walls. No one is the default since.
//!
//! The cook is unchanged (every one still holds the drawn walls, for the
//! racers): the filter is at the query, the same one the sweeps'
//! original-only modes use (`keep_original`).

use crate::region_geometry::{PhysicsTri, Triangles};

/// Developer > Handling model > Drawn walls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawnWalls {
    /// The racers alone meet them; the player's car and traffic meet the
    /// original's polygons alone (the default 2026-12-10 to 2026-12-11).
    RacersOnly,
    /// Every car meets them, the runtime until 2026-12-10.
    Everyone,
    /// No car meets them: the original's polygons alone for every car, as
    /// the original's (the default since 2026-12-11).
    NoOne,
}

impl DrawnWalls {
    /// The setting's choices, in its order.
    pub const LABELS: [&'static str; 3] = ["Racers only", "Everyone", "No one"];

    /// From the setting's value (its choice's index).
    pub fn from_choice(value: f32) -> Self {
        match value.round() as i32 {
            0 => Self::RacersOnly,
            1 => Self::Everyone,
            _ => Self::NoOne,
        }
    }

    /// Whether the player's car meets them, and so its reset's obstruction
    /// tests (`car_reset::GridWalls`).
    pub fn player(self) -> bool {
        self == Self::Everyone
    }

    /// Whether traffic meets them.
    pub fn traffic(self) -> bool {
        self == Self::Everyone
    }

    /// Whether the racers meet them.
    pub fn racers(self) -> bool {
        self != Self::NoOne
    }
}

/// Whether a triangle is one of the drawn walls: a body collision with no
/// original polygon behind it.
pub fn is_drawn_wall(triangle: &PhysicsTri) -> bool {
    triangle.body_collision && !triangle.original_collision
}

/// A query's candidates kept to the original's polygons, the drawn walls
/// (and anything else not the original's) taken out, the order kept.
pub fn keep_original(candidates: &mut Vec<usize>, triangles: &(impl Triangles + ?Sized)) {
    candidates.retain(|&index| {
        triangles
            .get(index)
            .is_some_and(|triangle| triangle.original_collision)
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tri(original: bool, body: bool) -> PhysicsTri {
        let mut triangle = PhysicsTri::inert();
        triangle.original_collision = original;
        triangle.body_collision = body;
        triangle
    }

    #[test]
    fn the_choices_are_read_in_order() {
        assert_eq!(DrawnWalls::from_choice(0.0), DrawnWalls::RacersOnly);
        assert_eq!(DrawnWalls::from_choice(1.0), DrawnWalls::Everyone);
        assert_eq!(DrawnWalls::from_choice(2.0), DrawnWalls::NoOne);
        assert_eq!(DrawnWalls::from_choice(7.0), DrawnWalls::NoOne);
        assert_eq!(DrawnWalls::LABELS.len(), 3);
    }

    #[test]
    fn the_choices_say_who_meets_them() {
        let policy = DrawnWalls::from_choice(0.0);
        assert!(!policy.player());
        assert!(!policy.traffic());
        assert!(policy.racers());
        assert!(DrawnWalls::Everyone.player() && DrawnWalls::Everyone.traffic());
        assert!(DrawnWalls::Everyone.racers());
        assert!(!DrawnWalls::NoOne.player() && !DrawnWalls::NoOne.racers());
    }

    #[test]
    fn the_filter_keeps_the_originals_polygons_in_order() {
        let triangles = vec![
            tri(true, true),
            tri(false, true),
            tri(true, false),
            tri(false, true),
        ];
        assert!(is_drawn_wall(&triangles[1]));
        assert!(!is_drawn_wall(&triangles[0]));
        let mut candidates = vec![0, 1, 2, 3, 9];
        keep_original(&mut candidates, &triangles);
        assert_eq!(candidates, vec![0, 2]);
    }
}
