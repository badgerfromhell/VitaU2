//! The shops' doors: where the career's shops are entered in free roam, and
//! where a car comes back out (2026-09-26).
//!
//! Read in `tools/research-run43/SHOPS.md` section 3 and `FOLLOWUP.md`
//! section 1. Three files join on hashes:
//!
//! - the shop records, `GLOBALB.BUN`'s career container `0x80034A10`,
//!   sub-chunk `0x34A12`: 24 of `0xA0` bytes, the name at `+0x00`, its
//!   `bStringHash` at `+0x38`, the door zone's hash at `+0x3C`, the type at
//!   `+0x50`, the career stage at `+0x9D`;
//! - the trigger zones, `TRACKS/ROUTESL4RA/PathsFreeRoam.bin`, chunk
//!   `0x3414A`: variable-length records, the type at `+0x00`, the centre at
//!   `+0x04`, the direction at `+0x0C`, the door's height at `+0x14`, the
//!   box at `+0x20`, the name hash at `+0x30`, the vertex count and the
//!   record's length at `+0x40`/`+0x42`, the vertices from `+0x44`; the 23
//!   shop doors are type 14, 15 m squares;
//! - the exit markers, `TRACKS/ROUTESL4RA/TrackPosMarkersFreeRoam.bin`,
//!   chunk `0x34146`: `0x30` bytes from the first 16-aligned offset in
//!   the chunk, the name hash at `+0x08`, the position
//!   at `+0x10`, a 16-bit heading at `+0x20`; one per shop, named by the
//!   shop's own hash, on the middle of the door quad's outer side.
//!
//! The original tests the car's x and y against the doors every frame in
//! career free roam (`0x5EB040`: a box, then an even-odd polygon,
//! `0x43D410`, `0x43D890`), shows the engage notice on entering one and
//! opens the shop on a button (`JOY_EVENT_REQUEST_ENGAGE_INFO`), with no
//! speed test and no cooldown. Where it puts the car on leaving is not
//! traced; the marker, facing out, is what the data supports.

/// What a shop is, its record's `+0x50` (`0x4FFEA0` names them).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShopKind {
    Garage,
    Graphics,
    Body,
    Performance,
    CarLot,
    Specialties,
    Uniques,
}

impl ShopKind {
    fn from_type(value: u8) -> Option<Self> {
        Some(match value {
            0 => ShopKind::Garage,
            1 => ShopKind::Graphics,
            2 => ShopKind::Body,
            3 => ShopKind::Performance,
            4 => ShopKind::CarLot,
            5 => ShopKind::Specialties,
            6 => ShopKind::Uniques,
            _ => return None,
        })
    }

    /// The record's `+0x50`, as [`Self::from_type`] reads it.
    pub fn record_type(self) -> u8 {
        match self {
            ShopKind::Garage => 0,
            ShopKind::Graphics => 1,
            ShopKind::Body => 2,
            ShopKind::Performance => 3,
            ShopKind::CarLot => 4,
            ShopKind::Specialties => 5,
            ShopKind::Uniques => 6,
        }
    }

    /// The engage dialog's header for the type.
    pub fn label(self) -> &'static str {
        match self {
            ShopKind::Garage => "Garage",
            ShopKind::Graphics => "Graphics Shop",
            ShopKind::Body => "Body Shop",
            ShopKind::Performance => "Performance Shop",
            ShopKind::CarLot => "Car Lot",
            ShopKind::Specialties => "Car Specialties Shop",
            ShopKind::Uniques => "Unique Parts",
        }
    }
}

/// A shop record.
#[derive(Clone, Debug, PartialEq)]
pub struct Shop {
    pub name: String,
    /// `+0x38`, `bStringHash` of the name: its exit marker's name.
    pub hash: u32,
    /// `+0x3C`: its door zone's name.
    pub zone_hash: u32,
    /// `+0x40`: its scene's file, `PARTSSHOP01.BIN`.
    #[allow(dead_code)]
    pub scene: String,
    pub kind: ShopKind,
    /// `+0x9D`: the career stage it opens at; free roam here is past them all.
    pub stage: u8,
}

/// A trigger zone.
#[derive(Clone, Debug, PartialEq)]
pub struct Zone {
    pub kind: u32,
    pub centre: [f32; 2],
    pub direction: [f32; 2],
    /// `+0x14`: the ground at the door.
    pub height: f32,
    pub box_min: [f32; 2],
    pub box_max: [f32; 2],
    pub name_hash: u32,
    /// `+0x34`, `+0x38`, `+0x3C`: on a traffic region (type 16) the spacing
    /// indices for traffic levels 2 and 3 (level 1's is `+0x30`, where a
    /// door keeps its name) and the region (`0x412950`, `0x418240`;
    /// `traffic`).
    pub words: [u32; 3],
    pub polygon: Vec<[f32; 2]>,
}

/// Where a car stands to leave a shop.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Marker {
    pub hash: u32,
    pub position: [f32; 3],
    /// Radians from +x, the way the car faces coming out: the marker's own
    /// 16-bit angle plus a quarter turn (the start line's `0x4000`,
    /// `0x42FC60`), which on every shop points out of the door quad.
    pub heading: f32,
}

/// A shop's door and where its car comes out.
#[derive(Clone, Debug, PartialEq)]
pub struct Entrance {
    pub shop: Shop,
    pub zone: Zone,
    pub exit: Option<Marker>,
}

/// The type of the shops' door zones.
pub const SHOP_ZONE: u32 = 14;

const CAREER_CONTAINER: u32 = 0x8003_4A10;
const SHOPS_CHUNK: u32 = 0x0003_4A12;
const SHOP_BYTES: usize = 0xA0;
const ZONES_CHUNK: u32 = 0x0003_414A;
const MARKERS_CHUNK: u32 = 0x0003_4146;
const MARKER_BYTES: usize = 0x30;

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    let b = bytes.get(at..at + 2)?;
    Some(u16::from_le_bytes([b[0], b[1]]))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    let b = bytes.get(at..at + 4)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn f32_at(bytes: &[u8], at: usize) -> Option<f32> {
    u32_at(bytes, at).map(f32::from_bits)
}

/// Every chunk `id` in `bytes`, descending into containers (the high bit),
/// as `(payload, size)`.
fn chunks(bytes: &[u8], id: u32) -> Vec<(usize, usize)> {
    fn walk(bytes: &[u8], start: usize, end: usize, id: u32, out: &mut Vec<(usize, usize)>) {
        let mut at = start;
        while at + 8 <= end {
            let (Some(chunk), Some(size)) = (u32_at(bytes, at), u32_at(bytes, at + 4)) else {
                return;
            };
            let size = size as usize;
            let Some(next) = (at + 8).checked_add(size).filter(|next| *next <= end) else {
                return;
            };
            if chunk == id {
                out.push((at + 8, size));
            }
            if chunk & 0x8000_0000 != 0 {
                walk(bytes, at + 8, next, id, out);
            }
            at = next;
        }
    }
    let mut out = Vec::new();
    walk(bytes, 0, bytes.len(), id, &mut out);
    out
}

/// The career's shop records: the first `0x34A12`, inside the first
/// `0x80034A10` (a second copy further on is the demo's).
pub fn parse_shops(globalb: &[u8]) -> Vec<Shop> {
    let Some((container, size)) = chunks(globalb, CAREER_CONTAINER).into_iter().next() else {
        return Vec::new();
    };
    let Some((payload, bytes)) = chunks(&globalb[..container + size], SHOPS_CHUNK)
        .into_iter()
        .find(|(payload, _)| *payload > container)
    else {
        return Vec::new();
    };
    (0..bytes / SHOP_BYTES)
        .filter_map(|index| {
            let at = payload + index * SHOP_BYTES;
            let text = |from: usize, to: usize| -> Option<String> {
                let text = globalb.get(at + from..at + to)?;
                let end = text.iter().position(|&b| b == 0).unwrap_or(text.len());
                Some(String::from_utf8_lossy(&text[..end]).into_owned())
            };
            Some(Shop {
                name: text(0, 0x38)?,
                hash: u32_at(globalb, at + 0x38)?,
                zone_hash: u32_at(globalb, at + 0x3C)?,
                scene: text(0x40, 0x50)?,
                kind: ShopKind::from_type(*globalb.get(at + 0x50)?)?,
                stage: *globalb.get(at + 0x9D)?,
            })
        })
        .collect()
}

/// Every trigger zone of a route file's `0x3414A`.
pub fn parse_zones(paths: &[u8]) -> Vec<Zone> {
    parse_zones_at(paths)
        .into_iter()
        .map(|(_, zone)| zone)
        .collect()
}

/// [`parse_zones`] with each record's offset in the file.
pub fn parse_zones_at(paths: &[u8]) -> Vec<(usize, Zone)> {
    let mut out = Vec::new();
    for (payload, size) in chunks(paths, ZONES_CHUNK) {
        let end = payload + size;
        let mut at = payload;
        while at + 0x44 <= end {
            let (Some(count), Some(length)) = (u16_at(paths, at + 0x40), u16_at(paths, at + 0x42))
            else {
                break;
            };
            let (count, length) = (usize::from(count), usize::from(length));
            if length < 0x44 || at + length > end || 0x44 + 8 * count > length {
                break;
            }
            let f = |offset: usize| f32_at(paths, at + offset).unwrap_or(0.0);
            out.push((
                at,
                Zone {
                    kind: u32_at(paths, at).unwrap_or(0),
                    centre: [f(0x04), f(0x08)],
                    direction: [f(0x0C), f(0x10)],
                    height: f(0x14),
                    box_min: [f(0x20), f(0x24)],
                    box_max: [f(0x28), f(0x2C)],
                    name_hash: u32_at(paths, at + 0x30).unwrap_or(0),
                    words: [0x34, 0x38, 0x3C].map(|offset| u32_at(paths, at + offset).unwrap_or(0)),
                    polygon: (0..count)
                        .map(|k| [f(0x44 + 8 * k), f(0x48 + 8 * k)])
                        .collect(),
                },
            ));
            at += length;
        }
    }
    out
}

/// Every position marker of a `TrackPosMarkers*.bin`.
pub fn parse_markers(markers: &[u8]) -> Vec<Marker> {
    let mut out = Vec::new();
    for (payload, size) in chunks(markers, MARKERS_CHUNK) {
        // The records start 16-aligned inside the chunk.
        let first = (payload + 15) & !15;
        let count = (payload + size).saturating_sub(first) / MARKER_BYTES;
        for index in 0..count {
            let at = first + index * MARKER_BYTES;
            let (Some(hash), Some(x), Some(y), Some(z), Some(angle)) = (
                u32_at(markers, at + 0x08),
                f32_at(markers, at + 0x10),
                f32_at(markers, at + 0x14),
                f32_at(markers, at + 0x18),
                u16_at(markers, at + 0x20),
            ) else {
                continue;
            };
            let turn = (u32::from(angle) + 0x4000) & 0xFFFF;
            out.push(Marker {
                hash,
                position: [x, y, z],
                heading: turn as f32 / 65_536.0 * std::f32::consts::TAU,
            });
        }
    }
    out
}

/// The shops' doors, joined: each type-14 zone to the shop it names, and
/// that shop's exit marker.
pub fn entrances(shops: &[Shop], zones: &[Zone], markers: &[Marker]) -> Vec<Entrance> {
    zones
        .iter()
        .filter(|zone| zone.kind == SHOP_ZONE)
        .filter_map(|zone| {
            let shop = shops.iter().find(|shop| shop.zone_hash == zone.name_hash)?;
            Some(Entrance {
                shop: shop.clone(),
                zone: zone.clone(),
                exit: markers
                    .iter()
                    .copied()
                    .find(|marker| marker.hash == shop.hash),
            })
        })
        .collect()
}

impl Zone {
    /// `0x5D9BF0`'s test: inside the box (`0x43D410` with no margin), both
    /// edges in (`min <= p` by `test ah,0x41; je`, `p <= max` by `test
    /// ah,0x5; jnp`), then inside the polygon by the even-odd rule
    /// (`0x43D890`). A point on a zone's upper edge is out by the polygon,
    /// not the box: an edge's crossing is counted only strictly left of it
    /// and only from its lower end (N4a's fixtures, N77's `upper_edge`).
    pub fn contains(&self, point: [f32; 2]) -> bool {
        if point[0] < self.box_min[0]
            || point[0] > self.box_max[0]
            || point[1] < self.box_min[1]
            || point[1] > self.box_max[1]
        {
            return false;
        }
        let mut inside = false;
        let count = self.polygon.len();
        for index in 0..count {
            let a = self.polygon[index];
            let b = self.polygon[(index + 1) % count];
            if (a[1] > point[1]) != (b[1] > point[1]) {
                let x = a[0] + (point[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
                if point[0] < x {
                    inside = !inside;
                }
            }
        }
        inside
    }

    pub fn area(&self) -> f32 {
        let count = self.polygon.len();
        0.5 * (0..count)
            .map(|index| {
                let a = self.polygon[index];
                let b = self.polygon[(index + 1) % count];
                a[0] * b[1] - b[0] * a[1]
            })
            .sum::<f32>()
            .abs()
    }
}

/// The door the car stands in, if any: its x and y inside a door quad, the
/// box then the polygon, with no test of height (`0x5D9BF0`: `0x43D410`,
/// `0x43D890`, as every key zone).
pub fn door_at(entrances: &[Entrance], position: [f32; 2]) -> Option<usize> {
    entrances
        .iter()
        .position(|entrance| entrance.zone.contains(position))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROUTES: &str = "../nfsu2/TRACKS/ROUTESL4RA";

    fn load() -> Option<Vec<Entrance>> {
        let globalb = std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN").ok()?;
        let paths = std::fs::read(format!("{ROUTES}/PathsFreeRoam.bin")).ok()?;
        let markers = std::fs::read(format!("{ROUTES}/TrackPosMarkersFreeRoam.bin")).ok()?;
        let shops = parse_shops(&globalb);
        assert_eq!(shops.len(), 24, "the career's shop records");
        let zones = parse_zones(&paths);
        assert_eq!(zones.len(), 671, "every zone of the free roam file");
        Some(entrances(&shops, &zones, &parse_markers(&markers)))
    }

    /// `0x43D410`'s box keeps both edges: a polygon reaching past the box
    /// still holds a point on the box's upper edge; on its own upper edge a
    /// point is out (the polygon's rule), on its lower edge in.
    #[test]
    fn the_box_keeps_both_edges_and_the_polygon_its_lower() {
        let zone = |polygon: Vec<[f32; 2]>| Zone {
            kind: 19,
            centre: [5.0, 5.0],
            direction: [1.0, 0.0],
            height: 0.0,
            box_min: [0.0, 0.0],
            box_max: [10.0, 10.0],
            name_hash: 0,
            words: [0; 3],
            polygon,
        };
        let wide = zone(vec![[0.0, 0.0], [20.0, 0.0], [20.0, 20.0], [0.0, 20.0]]);
        assert!(wide.contains([10.0, 5.0]));
        assert!(wide.contains([5.0, 10.0]));
        assert!(!wide.contains([10.5, 5.0]));
        let square = zone(vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]]);
        assert!(!square.contains([10.0, 5.0]));
        assert!(!square.contains([5.0, 10.0]));
        assert!(square.contains([0.0, 5.0]) && square.contains([5.0, 0.0]));
    }

    /// A kind gives back the record type it was read from.
    #[test]
    fn a_kind_keeps_its_record_type() {
        for value in 0..=6u8 {
            let kind = ShopKind::from_type(value).expect("a shop type");
            assert_eq!(kind.record_type(), value);
        }
        assert_eq!(ShopKind::from_type(7), None);
    }

    /// Every door's roll-up door is a world placement its shop scenes move
    /// (`door_trigger`, `WAM_NIS_DOOR_CONTROL_MSG`).
    #[test]
    fn every_door_has_its_roll_up_placement() {
        let Some(doors) = load() else {
            return;
        };
        let Ok(bundle) = std::fs::read("../nfsu2/TRACKS/L4RA.BUN") else {
            return;
        };
        let scene = crate::world_anim::Scene::parse(&bundle).unwrap();
        for door in &doors {
            let found = scene
                .placements
                .iter()
                .filter(|p| p.door_trigger == door.zone.name_hash)
                .count();
            println!("{} {found}", door.shop.name);
            assert_eq!(found, 1, "{}", door.shop.name);
        }
    }

    /// The 23 doors, each a 15 m square joined to its shop and its exit, as
    /// the report has them.
    #[test]
    fn every_door_joins_its_shop_and_its_exit() {
        let Some(doors) = load() else {
            return;
        };
        assert_eq!(doors.len(), 23);
        for door in &doors {
            assert!(
                (door.zone.area() - 225.0).abs() < 1.0,
                "{} {}",
                door.shop.name,
                door.zone.area()
            );
            let exit = door
                .exit
                .unwrap_or_else(|| panic!("{} has no exit", door.shop.name));
            let out = [
                exit.position[0] - door.zone.centre[0],
                exit.position[1] - door.zone.centre[1],
            ];
            assert!(
                (out[0].hypot(out[1]) - 7.5).abs() < 0.1,
                "{} exit",
                door.shop.name
            );
            // Facing out of the door.
            let facing = [exit.heading.cos(), exit.heading.sin()];
            assert!(
                facing[0] * out[0] + facing[1] * out[1] > 7.0,
                "{} faces in",
                door.shop.name
            );
        }
        let crib = doors
            .iter()
            .find(|door| door.shop.name == "CRIB_1")
            .expect("the garage");
        assert_eq!(crib.shop.kind, ShopKind::Garage);
        assert!(
            (crib.zone.centre[0] - 654.2).abs() < 0.1 && (crib.zone.centre[1] + 101.5).abs() < 0.1
        );
        assert!(crib.zone.contains(crib.zone.centre));
        assert!(!crib
            .zone
            .contains([crib.zone.centre[0] + 12.0, crib.zone.centre[1]]));
        let lots = doors
            .iter()
            .filter(|door| door.shop.kind == ShopKind::CarLot)
            .count();
        let perf = doors
            .iter()
            .filter(|door| door.shop.kind == ShopKind::Performance)
            .count();
        assert_eq!((lots, perf), (3, 5));
    }

    /// Every exit marker stands within 0.6 m of its door zone's height but
    /// `CC_BODYSHOP_1`'s, authored 180 m over it: the original puts the
    /// marker on the road (`0x431990`) and never reads that height, and
    /// run 0044 dropped the car from it nine times.
    #[test]
    fn one_exit_marker_is_authored_in_the_sky() {
        let Some(doors) = load() else {
            return;
        };
        for door in &doors {
            let exit = door.exit.expect("an exit");
            let over = exit.position[2] - door.zone.height;
            if door.shop.name == "CC_BODYSHOP_1" {
                assert!((over - 180.04).abs() < 0.05, "{over}");
            } else {
                assert!(over.abs() < 0.6, "{} {over}", door.shop.name);
            }
        }
    }

    /// A car in the garage's door finds it at any height, as the original
    /// (`0x5D9BF0` tests x and y), and one beside it does not.
    #[test]
    fn the_door_is_found_where_the_car_stands() {
        let Some(doors) = load() else {
            return;
        };
        let crib = doors
            .iter()
            .position(|door| door.shop.name == "CRIB_1")
            .unwrap();
        let [x, y] = doors[crib].zone.centre;
        assert_eq!(door_at(&doors, [x, y]), Some(crib));
        assert_eq!(door_at(&doors, [x + 40.0, y]), None);
    }
}
