//! The names behind the save's hashes (ours, a request of
//! 2026-11-09: a save a person can read). The save keeps races, sponsors,
//! shops, messages and parts by their names' `bStringHash`, as the original
//! does; these tables give each hash its name from `GLOBALB.BUN`, so the file
//! can say `S5_STREET_23` where it said `8066BFB9`, and a hand-typed name
//! reads back to the same hash (`savegame::hash_token`).
//!
//! Only a name whose own hash is the hash is kept (`bStringHash` is case
//! sensitive): a table entry whose name hashes otherwise is left out, and
//! that hash stays hex in the file. Every hash the tables hold is known by
//! its kind, named or not (a vinyl or a paint is a part with no name of its
//! own), for the save's check.
//!
//! Held for the life of a run, so kept small: one sorted array of 12-byte
//! entries and one string for the names, about 300 KB for the shipped game.

use std::collections::HashMap;

use crate::car_materials::bstring_hash;

/// What a name names, for the save's check: a race named where a part
/// belongs is still a mistake.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Event,
    Sponsor,
    Shop,
    Place,
    Message,
    Part,
}

#[derive(Clone, Copy, Debug)]
struct Entry {
    hash: u32,
    at: u32,
    /// 0: known, no name.
    len: u16,
    kind: Kind,
}

/// Every hash the save can hold, by hash, and the names of those that have
/// one.
#[derive(Clone, Debug, Default)]
pub struct Names {
    entries: Vec<Entry>,
    arena: String,
}

/// The tables as they are read, before [`Builder::build`] packs them.
#[derive(Default)]
pub struct Builder {
    named: HashMap<u32, (Kind, String)>,
    known: HashMap<u32, Kind>,
}

impl Builder {
    /// `hash` as one of `kind`, and `name` for it when its own hash is `hash`
    /// (as written, or upper case) and it can stand in a list; the first
    /// kept.
    pub fn add(&mut self, kind: Kind, name: &str, hash: u32) {
        self.known.entry(hash).or_insert(kind);
        let name = if bstring_hash(name) == hash {
            name.to_string()
        } else if bstring_hash(&name.to_ascii_uppercase()) == hash {
            name.to_ascii_uppercase()
        } else {
            return;
        };
        if writable(&name) {
            self.named.entry(hash).or_insert((kind, name));
        }
    }

    /// `hash` as one of `kind`, with no name.
    pub fn know(&mut self, kind: Kind, hash: u32) {
        self.known.entry(hash).or_insert(kind);
    }

    pub fn build(self) -> Names {
        let mut names = Names::default();
        let mut entries: Vec<Entry> = Vec::with_capacity(self.known.len());
        for (hash, kind) in self.known {
            let (at, len) = match self.named.get(&hash) {
                Some((_, name)) => {
                    let at = names.arena.len() as u32;
                    names.arena.push_str(name);
                    (at, name.len() as u16)
                }
                None => (0, 0),
            };
            entries.push(Entry {
                hash,
                at,
                len,
                kind,
            });
        }
        entries.sort_unstable_by_key(|entry| entry.hash);
        names.arena.shrink_to_fit();
        names.entries = entries;
        names
    }
}

impl Names {
    /// The tables of `GLOBALB.BUN`: the career's events, sponsors, shops and
    /// special places, the retained messages' definitions and the parts
    /// database's parts.
    pub fn from_globalb(globalb: &[u8]) -> Names {
        Names::from_globalb_with_cars(globalb, &[])
    }

    /// As [`Names::from_globalb`], and the kit parts' base names built as
    /// their geometry is (`owner + infix + piece`, LOD A's without its
    /// letter) for the owners among `cars` (the `CARS` folder's names) and
    /// the catalogue's own names (`WHEELS` and the like) in the name pool.
    pub fn from_globalb_with_cars(globalb: &[u8], cars: &[String]) -> Names {
        let mut names = Builder::default();
        if let Some(catalogue) = crate::career::Catalogue::parse(globalb) {
            for event in &catalogue.events {
                names.add(Kind::Event, &event.name, event.hash);
            }
            // The missions `won` keeps beside the races (the shoots, covers,
            // deliveries and unique parts done; `career_progress::Career::
            // replay`), nameless in the catalogue: known, or a career with
            // one done fails `savegame::check` (the PC profile's import
            // found it, 2026-11-14).
            for objective in &catalogue.objectives {
                names.know(Kind::Event, objective.hash);
            }
            for sponsor in &catalogue.sponsors {
                names.add(Kind::Sponsor, &sponsor.name, sponsor.hash);
            }
            for shop in &catalogue.shops {
                names.add(Kind::Shop, &shop.name, shop.hash);
            }
            for place in &catalogue.places {
                names.add(Kind::Place, &place.name, place.hash);
            }
        }
        if let Some(messages) = crate::sms_data::MessageData::parse(globalb) {
            for message in &messages.messages {
                names.add(Kind::Message, &message.name, message.hash);
            }
        }
        if let Some(db) = crate::car_parts_db::PartsDatabase::parse(globalb) {
            for part in &db.parts {
                names.know(Kind::Part, part.hash);
            }
            // A part with no geometry is named by its catalogue name, which
            // is one of the pool's strings; the pool's strings are the
            // owners' names too.
            let pool = crate::car_customisation::part_names(globalb);
            for name in &pool {
                let hash = bstring_hash(name);
                if names.known.get(&hash) == Some(&Kind::Part) {
                    names.add(Kind::Part, name, hash);
                }
            }
            let mut owners: HashMap<u32, &str> = cars
                .iter()
                .map(|car| (bstring_hash(car), car.as_str()))
                .collect();
            for name in &pool {
                owners.entry(bstring_hash(name)).or_insert(name.as_str());
            }
            for part in &db.parts {
                let base = db
                    .owner_hash(part)
                    .and_then(|owner| owners.get(&owner))
                    .and_then(|owner| db.lod_name(part, owner, false, 0))
                    .and_then(|lod| lod.strip_suffix("_A").map(str::to_string));
                if let Some(base) = base {
                    names.add(Kind::Part, &base, part.hash);
                }
                names.add(Kind::Part, db.name(part), part.hash);
            }
        }
        names.build()
    }

    fn entry(&self, hash: u32) -> Option<&Entry> {
        self.entries
            .binary_search_by_key(&hash, |entry| entry.hash)
            .ok()
            .map(|at| &self.entries[at])
    }

    /// The name the file writes for `hash`, if it has one.
    pub fn name(&self, hash: u32) -> Option<&str> {
        let entry = self.entry(hash)?;
        (entry.len > 0)
            .then(|| {
                self.arena
                    .get(entry.at as usize..entry.at as usize + usize::from(entry.len))
            })
            .flatten()
    }

    /// What a hash the tables hold is, named or not.
    pub fn kind(&self, hash: u32) -> Option<Kind> {
        self.entry(hash).map(|entry| entry.kind)
    }

    /// Whether the tables hold any of `kind` (a table that did not read
    /// checks nothing).
    pub fn has(&self, kind: Kind) -> bool {
        self.entries.iter().any(|entry| entry.kind == kind)
    }

    /// Every named hash, its kind and its name.
    pub fn named(&self) -> impl Iterator<Item = (u32, Kind, &str)> {
        self.entries
            .iter()
            .filter(|entry| entry.len > 0)
            .filter_map(|entry| Some((entry.hash, entry.kind, self.name(entry.hash)?)))
    }

    /// Hashes known, and named.
    pub fn counts(&self) -> (usize, usize) {
        (
            self.entries.len(),
            self.entries.iter().filter(|entry| entry.len > 0).count(),
        )
    }

    /// What it holds on the heap.
    pub fn bytes(&self) -> usize {
        self.entries.capacity() * std::mem::size_of::<Entry>() + self.arena.capacity()
    }
}

/// Whether a name can stand in the file where a hash would: not empty, no
/// separator the lines use, and not eight hex digits (which read as a hash).
pub fn writable(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_graphic() && !matches!(c, ',' | ':' | '=' | '#'))
        && !(name.len() == 8 && name.chars().all(|c| c.is_ascii_hexdigit()))
        && !name.starts_with("0x")
        && !name.starts_with("0X")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(path: &str) -> Option<String> {
        ["../"]
            .iter()
            .map(|root| format!("{root}{path}"))
            .find(|path| std::path::Path::new(path).exists())
    }

    /// The shipped tables name what the saves hold: the races, the
    /// messages and most parts, each hashing back to itself, small enough
    /// to keep for a run.
    #[test]
    fn the_tables_name_the_hashes() {
        let Some(globalb) = game("nfsu2/GLOBAL/GLOBALB.BUN").and_then(|p| std::fs::read(p).ok())
        else {
            return;
        };
        let cars: Vec<String> = game("nfsu2/CARS")
            .and_then(|dir| std::fs::read_dir(dir).ok())
            .map(|dir| {
                dir.filter_map(|entry| entry.ok()?.file_name().into_string().ok())
                    .collect()
            })
            .unwrap_or_default();
        let names = Names::from_globalb_with_cars(&globalb, &cars);
        let count = |kind| names.named().filter(|(_, k, _)| *k == kind).count();
        println!(
            "events {} sponsors {} shops {} places {} messages {} parts {}; {:?} known/named, {} bytes",
            count(Kind::Event),
            count(Kind::Sponsor),
            count(Kind::Shop),
            count(Kind::Place),
            count(Kind::Message),
            count(Kind::Part),
            names.counts(),
            names.bytes()
        );
        assert!(count(Kind::Event) > 100);
        assert!(count(Kind::Message) > 100);
        assert!(count(Kind::Part) > 5000);
        assert!(names.bytes() < 512 * 1024, "{}", names.bytes());
        for (hash, _, name) in names.named() {
            assert_eq!(bstring_hash(name), hash, "{name}");
            assert!(writable(name), "{name}");
        }
        assert_eq!(names.kind(crate::career_dday::EVENT_B), Some(Kind::Event));
        assert_eq!(
            names.name(crate::career_dday::EVENT_B),
            Some("DDAY_EVENT_B")
        );
        assert!(names.has(Kind::Part));
    }

    #[test]
    fn a_name_that_reads_as_hex_is_not_written() {
        assert!(writable("S5_STREET_23"));
        assert!(writable("1.8.1"));
        assert!(!writable("DEADBEEF"));
        assert!(!writable("0x12"));
        assert!(!writable("A,B"));
        assert!(!writable("A B"));
        assert!(!writable(""));
        let mut builder = Builder::default();
        builder.add(Kind::Event, "S5_STREET_23", bstring_hash("S5_STREET_23"));
        builder.add(Kind::Event, "wrong", 0x1234);
        builder.know(Kind::Part, 0x99);
        let names = builder.build();
        assert_eq!(
            names.name(bstring_hash("S5_STREET_23")),
            Some("S5_STREET_23")
        );
        assert_eq!(
            (names.name(0x1234), names.kind(0x1234)),
            (None, Some(Kind::Event))
        );
        assert_eq!(
            (names.name(0x99), names.kind(0x99)),
            (None, Some(Kind::Part))
        );
        assert_eq!(names.kind(0x98), None);
    }
}
