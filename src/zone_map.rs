//! The route file's zones by where the car is (ours, item 62, 2026-12-26).
//!
//! The game asks which zones hold the car every frame for the tips, the cash,
//! the races' offers, the photographers and the magazines' meeting places,
//! and which tips and pickups to mark. Each question walked every zone of
//! `PathsFreeRoam.bin`, a record of two cache lines and more: in a career's
//! free roam that was the third to a half of a millisecond the frame spent
//! there before the physics over a race's.
//!
//! [`ZoneMap`] keeps the zones whose box comes near a centre, and looks at no
//! other until the car has left it; [`of_kind`] a kind's places apart.
//!
//! [`SuvModels`] is a like case: the career's keys ask each frame whether a
//! car of the garage is an SUV, and a car's record was searched for from the
//! top of `GLOBALB.BUN` for each.

use crate::career_race::KeyZone;
use crate::shops::Zone;

/// How far the car may go from the centre before the zones are gone through
/// again, metres.
const REACH: f32 = 150.0;
/// What the boxes are held against the centre by: over [`REACH`] by more
/// than its rounding.
const TAKEN: f32 = REACH + 1.0;

/// A zone holding the point asked about: it holds it whoever asks again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Here {
    /// Its index in the file's zones.
    pub at: usize,
    pub kind: u32,
    pub name_hash: u32,
}

impl KeyZone for Here {
    fn kind(&self) -> u32 {
        self.kind
    }
    fn name_hash(&self) -> u32 {
        self.name_hash
    }
    fn holds(&self, _: [f32; 2]) -> bool {
        true
    }
}

/// The zones around the car.
#[derive(Debug, Default)]
pub struct ZoneMap {
    centre: Option<[f32; 2]>,
    near: Vec<usize>,
    here: Vec<Here>,
}

impl ZoneMap {
    /// The zones of `zones` that hold `point`, in the file's order; the same
    /// `zones` every call.
    pub fn here(&mut self, zones: &[Zone], point: [f32; 2]) -> &[Here] {
        let stays = self.centre.is_some_and(|centre| {
            (point[0] - centre[0]).abs() <= REACH && (point[1] - centre[1]).abs() <= REACH
        });
        if !stays {
            self.centre = Some(point);
            self.near.clear();
            self.near.extend(
                zones
                    .iter()
                    .enumerate()
                    .filter(|(_, zone)| {
                        (0..2).all(|axis| {
                            zone.box_min[axis] <= point[axis] + TAKEN
                                && zone.box_max[axis] >= point[axis] - TAKEN
                        })
                    })
                    .map(|(at, _)| at),
            );
        }
        self.here.clear();
        self.here.extend(
            self.near
                .iter()
                .filter(|&&at| zones[at].contains(point))
                .map(|&at| Here {
                    at,
                    kind: zones[at].kind,
                    name_hash: zones[at].name_hash,
                }),
        );
        &self.here
    }
}

/// A kind's zones with their centres, in the file's order.
pub fn of_kind(zones: &[Zone], kind: u32) -> Vec<(usize, [f32; 2])> {
    zones
        .iter()
        .enumerate()
        .filter(|(_, zone)| zone.kind == kind)
        .map(|(at, zone)| (at, zone.centre))
        .collect()
}

/// Which car models are SUVs, each read once.
#[derive(Debug, Default)]
pub struct SuvModels(Vec<(String, bool)>);

impl SuvModels {
    /// Whether `model` is one: what `read` says the first time it is asked.
    pub fn is_suv(&mut self, model: &str, read: impl FnOnce(&str) -> bool) -> bool {
        if let Some((_, suv)) = self.0.iter().find(|(name, _)| name == model) {
            return *suv;
        }
        let suv = read(model);
        self.0.push((model.to_string(), suv));
        suv
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PATHS: &str = "../nfsu2/TRACKS/ROUTESL4RA/PathsFreeRoam.bin";

    fn zones() -> Option<Vec<Zone>> {
        Some(crate::shops::parse_zones(&std::fs::read(PATHS).ok()?))
    }

    /// A drive over the city: steps of a car's speed, now and then a
    /// teleport, and stops inside zones' boxes.
    fn drive(zones: &[Zone], frames: usize) -> Vec<[f32; 2]> {
        let mut state = 0x2026_1226u32;
        let mut draw = || {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 8) as f32 / 16_777_216.0
        };
        let mut at = zones[0].centre;
        let mut heading = 0.0f32;
        (0..frames)
            .map(|frame| {
                if frame % 400 == 0 {
                    let zone = &zones[(draw() * zones.len() as f32) as usize % zones.len()];
                    at = [0, 1].map(|axis| {
                        zone.box_min[axis] + draw() * (zone.box_max[axis] - zone.box_min[axis])
                    });
                }
                heading += (draw() - 0.5) * 0.2;
                at = [at[0] + heading.cos() * 1.8, at[1] + heading.sin() * 1.8];
                at
            })
            .collect()
    }

    fn walked(zones: &[Zone], point: [f32; 2]) -> Vec<Here> {
        zones
            .iter()
            .enumerate()
            .filter(|(_, zone)| zone.contains(point))
            .map(|(at, zone)| Here {
                at,
                kind: zone.kind,
                name_hash: zone.name_hash,
            })
            .collect()
    }

    /// Anywhere on a drive the map names the zones a walk of them all does,
    /// in its order, on a box's edges too.
    #[test]
    fn the_map_names_the_zones_a_walk_finds() {
        let Some(zones) = zones() else { return };
        let mut map = ZoneMap::default();
        let mut held = 0;
        for point in drive(&zones, 60_000) {
            let want = walked(&zones, point);
            assert_eq!(map.here(&zones, point), want, "{point:?}");
            held += usize::from(!want.is_empty());
        }
        assert!(held > 5_000, "{held}");
        for zone in &zones {
            for point in [zone.box_min, zone.box_max, zone.centre] {
                assert_eq!(map.here(&zones, point), walked(&zones, point));
            }
        }
        assert_eq!(map.here(&zones, [f32::NAN, 0.0]), []);
        assert_eq!(
            map.here(&zones, zones[0].centre),
            walked(&zones, zones[0].centre)
        );
    }

    /// The races' offers, the photographers and the meeting places answer
    /// from the zones here what they answer from all of them.
    #[test]
    fn who_asks_of_the_zones_here_hears_the_same() {
        let (Some(zones), Ok(globalb)) = (zones(), std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN"))
        else {
            return;
        };
        let catalogue = crate::career::Catalogue::parse(&globalb).expect("a catalogue");
        let listed: Vec<usize> = (0..catalogue.events.len()).collect();
        let data = crate::sms_data::MessageData::parse(&globalb).expect("the messages");
        let shoots = crate::career_shoots::rows(&globalb);
        let never = |_: u32| false;
        let mut map = ZoneMap::default();
        let mut met = [0usize; 4];
        for point in drive(&zones, 40_000) {
            let here = map.here(&zones, point);
            let offer = crate::career_race::offer(&catalogue, &listed, &zones, point);
            let from_here = crate::career_race::offer(&catalogue, &listed, here, point)
                .map(|(at, event)| (here[at].at, event));
            assert_eq!(offer, from_here);
            let shoot = |found: Option<&crate::career_shoots::Shoot>| found.map(|row| row.index);
            let always = |_: u32| true;
            let all = crate::career_shoots::at_zone(&shoots, &never, &always, None, &zones, point);
            let some = crate::career_shoots::at_zone(&shoots, &never, &always, None, here, point);
            let shot = shoot(all);
            assert_eq!(shot, shoot(some));
            let mut meeting = [None; 2];
            for stage in 0..6 {
                let all = crate::magazine_task::meeting(&data, stage, 99, &never, &zones, point);
                let some = crate::magazine_task::meeting(&data, stage, 99, &never, here, point);
                assert_eq!(all, some);
                meeting[0] = meeting[0].or(all);
                let all = crate::unique_task::meeting(&data, stage, 99, &never, &zones, point);
                let some = crate::unique_task::meeting(&data, stage, 99, &never, here, point);
                assert_eq!(all, some);
                meeting[1] = meeting[1].or(all);
            }
            for (count, met_one) in met.iter_mut().zip([
                offer.is_some(),
                shot.is_some(),
                meeting[0].is_some(),
                meeting[1].is_some(),
            ]) {
                *count += usize::from(met_one);
            }
        }
        assert!(met.iter().all(|&count| count > 0), "{met:?}");
    }

    #[test]
    fn a_kind_is_the_files_zones_of_it() {
        let Some(zones) = zones() else { return };
        for kind in [18, 19] {
            let kept = of_kind(&zones, kind);
            assert!(!kept.is_empty());
            let want = zones
                .iter()
                .enumerate()
                .filter(|(_, zone)| zone.kind == kind);
            assert!(kept
                .iter()
                .copied()
                .eq(want.map(|(at, zone)| (at, zone.centre))));
        }
    }

    #[test]
    fn a_model_is_read_once() {
        let mut models = SuvModels::default();
        let mut reads = 0;
        for _ in 0..3 {
            for (model, suv) in [("HUMMER", true), ("240SX", false)] {
                assert_eq!(
                    models.is_suv(model, |name| {
                        reads += 1;
                        name == "HUMMER"
                    }),
                    suv
                );
            }
        }
        assert_eq!(reads, 2);
    }

    /// `cargo test --release --bin pcdrive -- zone_walks_cost --ignored
    /// --nocapture`: a career's free roam frame's walks before the physics
    /// and for the markers, and what they are now.
    #[test]
    #[ignore]
    fn zone_walks_cost() {
        let (Some(zones), Ok(globalb)) = (zones(), std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN"))
        else {
            return;
        };
        let drive = drive(&zones, 20_000);
        let timed = |name: &str, each: &mut dyn FnMut([f32; 2]) -> usize| {
            let started = std::time::Instant::now();
            let sum: usize = drive.iter().map(|&point| each(point)).sum();
            let us = started.elapsed().as_secs_f64() * 1e6 / drive.len() as f64;
            println!("{name}: {us:.2} us a frame ({sum})");
        };
        println!(
            "{} zones of {} bytes",
            zones.len(),
            std::mem::size_of::<Zone>()
        );
        timed("a walk of the zones a kind, five of them", &mut |point| {
            [18, 19, 13, 14, 15]
                .into_iter()
                .filter(|&kind| {
                    zones
                        .iter()
                        .any(|zone| zone.kind == kind && zone.contains(point))
                })
                .count()
        });
        let mut map = ZoneMap::default();
        timed("the map", &mut |point| {
            let here = map.here(&zones, point);
            [18, 19, 13, 14, 15]
                .into_iter()
                .filter(|&kind| here.iter().any(|zone| zone.kind == kind))
                .count()
        });
        let near = |centre: [f32; 2], point| {
            usize::from(crate::event_markers::in_reach(centre, point).is_some())
        };
        timed("the markers' two walks", &mut |point| {
            [18, 19]
                .into_iter()
                .map(|kind| {
                    zones
                        .iter()
                        .filter(|zone| zone.kind == kind)
                        .map(|zone| near(zone.centre, point))
                        .sum::<usize>()
                })
                .sum()
        });
        let kinds = [18, 19].map(|kind| of_kind(&zones, kind));
        timed("the two kinds apart", &mut |point| {
            kinds
                .iter()
                .flatten()
                .map(|&(_, centre)| near(centre, point))
                .sum()
        });
        timed("a car's record searched for", &mut |_| {
            crate::car_suspension::find_record(std::hint::black_box(&globalb), "HUMMER")
                .unwrap_or(0)
        });
    }
}
