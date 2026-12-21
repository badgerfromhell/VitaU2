//! Bayview's districts, and Rachel's line naming a hidden race's
//! (`tools/research-speech/SPEECH_TRIGGERS.md`).
//!
//! **The districts**: the free roam's path file's zones of kind 17
//! (`PathsFreeRoam.bin`'s `0x3414A`), each named by its `+0x30`, the hash of
//! one of the thirteen names of `0x800C38` (`0x5D3DE0`, the names hashed by
//! `0x43DB50` on first use). A name's key is `NEIGHBOURHOOD_<name>`
//! (`0x79B864`, `0x50B9C0`). EL_NORTE names no zone.
//!
//! **The car's district** (`0x5EB040`, the player car's `+0x9B0` to
//! `+0x9B8`): the zone of kind 17 under the car, asked each eighth frame
//! (`0x7FB724`) or each frame while none was found; a new zone found sets
//! the car's key, which no zone leaves standing.
//!
//! **The line** (`0x525650`, the objective manager's, `Manager::district_entered`):
//! the car's key changed, the thread idle and five minutes of career time
//! since the last, an event of the career's list drawn (`0x500970`) whose
//! trigger zone (`0x4FFC50`, kinds 13 to 15) stands in another district
//! of the thirteen: Intro_Events `[0x10, mask, 8 or 0x10]`, the last a
//! draw of two (`0x510F70`).
//!
//! `0x500970` counts the list's hidden events (`+0x7F`), draws one of that
//! count and takes that place among all the list's events, hidden or not:
//! the original's own walk, kept.

use crate::rain_precip::{self, Cover};
use crate::shops::Zone;

/// The districts' zone kind (`0x5D9BF0(.., 0x11, 0)`).
pub const DISTRICT_ZONE: u32 = 0x11;
/// The kinds an event's trigger zone is found among (`0x4FFC50`, `0xE000`).
pub const EVENT_ZONES: u32 = 0xE000;

/// `0x800C38`'s names, in its order.
pub const NAMES: [&str; 13] = [
    "JACKSON_HEIGHTS",
    "PIGEON_PARK",
    "BEACON_HILL_EAST",
    "BEACON_HILL_WEST",
    "HOTELS",
    "FINANCE",
    "FORT_UNION",
    "EL_NORTE",
    "SOUTH_MARKET",
    "STADIUM",
    "AIRPORT",
    "COAL_HARBOUR_EAST",
    "COAL_HARBOUR_WEST",
];

/// The game's string hash (`0x43DB50`).
pub fn hash(text: &str) -> u32 {
    text.bytes().fold(0xFFFF_FFFF, |h: u32, b| {
        h.wrapping_mul(33).wrapping_add(u32::from(b))
    })
}

/// A zone's name hash to its key, `NEIGHBOURHOOD_<name>`; 0 for none.
pub fn key_of(name_hash: u32) -> u32 {
    NAMES
        .iter()
        .find(|name| hash(name) == name_hash)
        .map_or(0, |name| hash(&format!("NEIGHBOURHOOD_{name}")))
}

/// The free roam's districts.
#[derive(Clone, Debug, Default)]
pub struct Districts {
    zones: Vec<Cover>,
    keys: Vec<u32>,
    /// The event trigger zones, their name hash and centre.
    events: Vec<(u32, [f32; 2])>,
}

impl Districts {
    pub fn new(zones: &[Zone]) -> Self {
        let mut districts = Districts::default();
        for zone in zones {
            if zone.kind == DISTRICT_ZONE {
                districts.zones.push(Cover {
                    kind: zone.kind,
                    height: zone.height,
                    min: zone.box_min,
                    max: zone.box_max,
                    polygon: zone.polygon.clone(),
                });
                districts.keys.push(key_of(zone.name_hash));
            } else if zone.kind < 32 && EVENT_ZONES & (1 << zone.kind) != 0 {
                districts.events.push((zone.name_hash, zone.centre));
            }
        }
        districts
    }

    pub fn len(&self) -> usize {
        self.zones.len()
    }

    /// The district zone holding `point` (`0x5D9BF0`).
    pub fn at(&self, point: [f32; 2]) -> Option<usize> {
        let at = [f64::from(point[0]), f64::from(point[1])];
        rain_precip::query(&self.zones, at, 1 << DISTRICT_ZONE, None)
    }

    /// A zone's key (0 for an unnamed zone).
    pub fn key(&self, zone: usize) -> u32 {
        self.keys.get(zone).copied().unwrap_or(0)
    }

    /// The key of the district an event's trigger zone stands in: its
    /// first zone of kinds 13 to 15 by name (`0x4FFC50`), the district at
    /// its centre (`+4`).
    pub fn event_key(&self, zone_hash: u32) -> Option<u32> {
        let &(_, centre) = self.events.iter().find(|(name, _)| *name == zone_hash)?;
        let key = self.key(self.at(centre)?);
        (key != 0).then_some(key)
    }
}

/// The player car's district (`0x5EB040`, `+0x9B0`, `+0x9B4`, `+0x9B8`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tracker {
    zone: Option<usize>,
    seen: Option<usize>,
    /// `+0x9B8`: the last district found's key.
    pub key: u32,
}

impl Tracker {
    /// One frame of free roam; `frame` the game's frame count.
    pub fn step(&mut self, districts: &Districts, point: [f32; 2], frame: u32) {
        if self.zone.is_none() || frame % 8 == 0 {
            self.zone = districts.at(point);
        }
        if self.zone != self.seen {
            if let Some(zone) = self.zone {
                self.key = districts.key(zone);
            }
            self.seen = self.zone;
        }
    }
}

/// `0x500970`: of the list's events, the hidden ones counted (`+0x7F`), a
/// draw of that count, and the event at that place among all of them.
/// `hidden` says whether each listed event is hidden.
pub fn drawn_event(hidden: &[bool], draw: &mut dyn FnMut(u32) -> u32) -> Option<usize> {
    let count = hidden.iter().filter(|&&h| h).count() as u32;
    if count == 0 {
        return None;
    }
    let place = draw(count) as usize;
    (place < hidden.len()).then_some(place)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PATHS: &str = "../nfsu2/TRACKS/ROUTESL4RA/PathsFreeRoam.bin";

    fn districts() -> Option<(Districts, Vec<Zone>)> {
        let zones = crate::shops::parse_zones(&std::fs::read(PATHS).ok()?);
        Some((Districts::new(&zones), zones))
    }

    #[test]
    fn the_thirteen_names_and_their_keys() {
        // The names `0x525650`'s table keys on, every one a mask.
        let keys: Vec<u32> = NAMES.iter().map(|n| key_of(hash(n))).collect();
        assert_eq!(keys[0], 0x5755_251F);
        assert_eq!(keys[7], 0x5A5D_44A3, "EL_NORTE");
        for key in keys {
            assert!(
                crate::objective_queue::district_mask(key).is_some(),
                "{key:08X}"
            );
        }
        assert_eq!(key_of(0x1234), 0);
    }

    #[test]
    fn the_free_roams_districts_and_the_car_in_one() {
        let Some((districts, zones)) = districts() else {
            return;
        };
        // 13 zones, one unnamed; every name but EL_NORTE's has one.
        assert_eq!(districts.len(), 13);
        let named: Vec<u32> = (0..13)
            .map(|z| districts.key(z))
            .filter(|&k| k != 0)
            .collect();
        assert_eq!(named.len(), 12);
        assert!(!named.contains(&key_of(hash("EL_NORTE"))));
        // The car standing in a district takes its key, and keeps it off
        // every district.
        let jackson = zones
            .iter()
            .find(|z| z.kind == DISTRICT_ZONE && z.name_hash == hash("JACKSON_HEIGHTS"))
            .unwrap();
        let inside = jackson
            .polygon
            .iter()
            .fold([0.0, 0.0], |a, p| [a[0] + p[0], a[1] + p[1]])
            .map(|v| v / jackson.polygon.len() as f32);
        let mut car = Tracker::default();
        car.step(&districts, inside, 3);
        assert_eq!(car.key, 0x5755_251F);
        car.step(&districts, [1.0e6, 1.0e6], 8);
        assert_eq!(car.key, 0x5755_251F);
        // Every career event's trigger zone found, most in a district.
        let found = zones
            .iter()
            .filter(|z| z.kind < 32 && EVENT_ZONES & (1 << z.kind) != 0)
            .filter(|z| districts.event_key(z.name_hash).is_some())
            .count();
        assert!(found > 0);
    }

    #[test]
    fn the_draw_counts_the_hidden_and_walks_them_all() {
        let mut draws = Vec::new();
        let mut draw = |n: u32| {
            draws.push(n);
            n - 1
        };
        // Two hidden of four: a draw of 2, the second place, not hidden.
        assert_eq!(drawn_event(&[false, false, true, true], &mut draw), Some(1));
        assert_eq!(drawn_event(&[false, false], &mut draw), None);
        assert_eq!(draws, [2]);
    }
}
