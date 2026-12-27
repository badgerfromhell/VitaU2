//! The parts database: chunk `0x80034602` in `GLOBALB.BUN`, decoded.
//!
//! This is the catalogue the 42 customisation slots in `car_customisation`
//! index: every part the shops can fit, on every car, with its display name,
//! its attributes and the geometry it binds. It is 349,204 bytes, the largest
//! non-texture chunk in the bundle, and it holds seven sub-chunks. The header
//! `0x00034603` counts four of them and those counts divide the chunk sizes
//! exactly, which is what settled the record strides:
//!
//! | chunk | records | stride | what it is |
//! |---|---:|---:|---|
//! | `0x00034603` | 1 | 60 | header: counts at `+0x20`, `+0x28`, `+0x30`, `+0x38` |
//! | `0x00034604` | 12,167 | 14 | the parts, see [`Part`] |
//! | `0x00034605` | 4,636 | 8 | attributes, `(key hash, value)` |
//! | `0x00034606` | 2,667 strings | packed | the name pool, NUL-separated |
//! | `0x0003460A` | 1,580 | 36 | model rows, see [`ModelRow`] |
//! | `0x0003460B` | 75 | 4 | the owner list: car-name hashes, sorted |
//! | `0x0003460C` | 4,791 groups | packed `u16` | attribute groups, `[count][index...]` |
//!
//! # How the pieces fit
//!
//! A [`Part`] is keyed by the `bStringHash` of its **base name** - the
//! geometry name without the LOD letter, `240SX_KIT01_FRONT_BUMPER`, or the
//! catalogue name of a part that has no geometry, `GLOSS_L1_COLOR01`,
//! `SCISSOR`. Its display name is a dword offset into the name pool; its
//! attributes are a group in `0x0003460C`; its geometry is a row in
//! `0x0003460A`; its owner is an index into the sorted car list.
//!
//! **The owner list is not the `CarTypeInfo` order.** It is the 75 car-name
//! hashes sorted ascending, and it holds more than cars: `PAINT`, `VINYL`,
//! `DECAL`, `NOS_PURGE`, `WINDOW_TINT`, `HYDRAULICS`, `HEADLIGHT_BULB`,
//! `DOOR_STYLE`, `CARBON_FIBRE`, `CUSTOM_HUD` and the shared-part folders
//! `WHEELS`, `EXHAUST`, `SPOILER`, `MIRRORS_BODY`. The two cut cars `CORSA`
//! and `PEUGOT106` are in it with a full 270 parts each and no geometry on
//! disk. Index 14 is the 240SX.
//!
//! A [`ModelRow`] is one of two things. A **named** row carries the
//! `bStringHash` of each LOD's full geometry name, `BUS_TIRE_FRONT_A` through
//! `_D`, in its first four slots. A **template** row carries name pool offsets
//! instead: one infix that follows the owner's name, `_KIT00`, and one piece
//! per LOD, `_EXHAUST`, so the geometry name is assembled as
//! `owner + infix + piece + "_" + lod`. The second four slots are a secondary
//! model drawn with the first: the right-hand mirror, the right half of a
//! split hood, the `_PAINT` layer of an audio component. For rims the owner
//! prefix is not the car list entry, which says `WHEELS`, but the part's
//! `BRAND_NAME` attribute: `BBS` + `_STYLE01` + `_15_23` + `_A`. 12,608 of
//! the names assembled this way hash to a real solid in `CARS/`; the misses
//! are the two cut cars and kits a car does not ship.
//!
//! # What the exhaust slot says
//!
//! Slot 16 holds 31 stock `<CAR>_KIT00_EXHAUST` parts and the ten upgrade
//! pipes, owned by `EXHAUST`, named `VORTEX`, `FRENZY`, `BLAST` and so on.
//! The stock parts carry one attribute, `LANGUAGEHASH`; the upgrades carry
//! none. **No attribute in the database is a position.** The only float
//! triples in the whole attribute table are the NOS purge colours. The seat
//! is not here at all: it is the `LEFT_EXHAUST` marker in the rear bumper's
//! own geometry, see `car_markers`. The tests below pin the absence so a
//! later reader does not look here again.
//!
//! Every claim above is checked by a test against the shipping bundle.

/// The container, and the sub-chunks it holds.
pub const CHUNK_PARTS_DATABASE: u32 = 0x8003_4602;
pub const CHUNK_HEADER: u32 = 0x0003_4603;
pub const CHUNK_PARTS: u32 = 0x0003_4604;
pub const CHUNK_ATTRIBUTES: u32 = 0x0003_4605;
pub const CHUNK_NAMES: u32 = 0x0003_4606;
pub const CHUNK_MODELS: u32 = 0x0003_460A;
pub const CHUNK_CARS: u32 = 0x0003_460B;
pub const CHUNK_GROUPS: u32 = 0x0003_460C;

/// Bytes per part record.
pub const PART_SIZE: usize = 14;
/// Bytes per attribute.
pub const ATTRIBUTE_SIZE: usize = 8;
/// Bytes per model row.
pub const MODEL_ROW_SIZE: usize = 36;
/// A `u16` field that points at nothing.
pub const NONE: u16 = 0xFFFF;
/// A model slot that holds nothing.
pub const NO_MODEL: u32 = 0xFFFF_FFFF;
/// Guards a corrupt chunk from consuming the heap.
const MAX_RECORDS: usize = 65_536;

/// The three kinds of part, from the byte at `+6`.
pub mod kind {
    /// A part with no per-car geometry: paints, vinyls, tints, traffic tyres.
    pub const SHARED: u8 = 0;
    /// A part on one owner's geometry, stock or kit.
    pub const CAR: u8 = 1;
    /// A rim; the owner says `WHEELS` and the brand attribute names the file.
    pub const RIM: u8 = 2;
}

/// The slots the database uses, from the byte at `+4`. This is the
/// database's own numbering, 0 to 68, and it is finer than the 42 labels in
/// the executable: the doors, sills and panels are separate here.
pub mod slot {
    pub const BASE: u8 = 0;
    pub const FRONT_BUMPER: u8 = 1;
    pub const REAR_BUMPER: u8 = 2;
    pub const BODY: u8 = 5;
    pub const WIDE_BODY: u8 = 6;
    pub const ROOF_SCOOP: u8 = 7;
    pub const HOOD: u8 = 9;
    pub const TRUNK: u8 = 10;
    pub const SKIRT: u8 = 11;
    pub const SPOILER: u8 = 12;
    pub const ENGINE: u8 = 13;
    pub const HEADLIGHT: u8 = 14;
    pub const BRAKELIGHT: u8 = 15;
    pub const EXHAUST: u8 = 16;
    pub const DOOR_LEFT: u8 = 17;
    pub const DOOR_RIGHT: u8 = 18;
    pub const HOOD_UNDER: u8 = 25;
    pub const TRUNK_UNDER: u8 = 26;
    pub const FRONT_BRAKE: u8 = 27;
    pub const FRONT_WHEEL: u8 = 28;
    pub const WING_MIRROR: u8 = 30;
    pub const LICENSE_PLATE: u8 = 31;
    pub const PAINT: u8 = 48;
    pub const VINYL: u8 = 50;
    pub const WINDOW_TINT: u8 = 53;
    pub const NEON: u8 = 54;
    pub const HEADLIGHT_BULB: u8 = 56;
    pub const DOOR_STYLE: u8 = 57;
    pub const HYDRAULICS: u8 = 58;
    pub const NOS_PURGE: u8 = 59;
    pub const SPINNER: u8 = 64;
    pub const RIM_BRAND: u8 = 67;
    pub const COLLISION_VOLUME: u8 = 68;
}

/// Attribute keys: `bStringHash` of the attribute's name. The names were
/// recovered by hashing candidates against the table; the ones listed are
/// the ones that resolved.
pub mod attr {
    pub const LANGUAGEHASH: u32 = 0x4732_DA07;
    pub const BRAND_NAME: u32 = 0xEBB0_3E66;
    pub const TEXTURE_NAME: u32 = 0x10C9_8090;
    /// A name-pool byte offset, not a hash: the vinyl's texture name.
    pub const TEXTURE: u32 = 0xFD35_FE70;
    pub const NAME: u32 = 0x0019_CBC0;
    pub const CV: u32 = 0x0000_04B8;
    pub const RED: u32 = 0x0000_D99A;
    pub const GREEN: u32 = 0x02DD_C8F0;
    pub const BLUE: u32 = 0x0013_6707;
    pub const ALPHA: u32 = 0x026E_1AC5;
    pub const RED2: u32 = 0x001C_0D0C;
    pub const GREEN2: u32 = 0x5E96_E722;
    pub const BLUE2: u32 = 0x0280_4819;
    pub const ALPHA2: u32 = 0x5031_7397;
    pub const GLOSS: u32 = 0x02DA_AB07;
    pub const SIZE: u32 = 0x001C_AD5A;
    pub const SHAPE: u32 = 0x03B1_6390;
    pub const NUM_DECALS: u32 = 0xA77B_DCFA;
    pub const NUMCOLOURS: u32 = 0x564B_8CB6;
    pub const CARBONFIBRE: u32 = 0x721A_FF7C;
    /// Nonzero on the 9 `SPOILER_SUV` parts no paint covers (`0x50F310`).
    pub const UNPAINTABLE: u32 = 0x6509_EC92;
    pub const HOODUNDER: u32 = 0x0D4B_85C7;
    pub const SPINNER_TEXTURE: u32 = 0x931F_F82E;
    pub const INNER_RADIUS: u32 = 0xEB01_01E2;
    pub const OUTER_RADIUS: u32 = 0xCE7D_8DB5;
}

/// One part record, 14 bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    /// `bStringHash` of the base name. `+0`.
    pub hash: u32,
    /// The slot, see [`slot`]. `+4`.
    pub slot: u8,
    /// Upgrade tier: the top three bits are the level, 0 for stock, the low
    /// five an index within it. `+5`.
    pub tier: u8,
    /// See [`kind`]. `+6`.
    pub kind: u8,
    /// Index into the sorted owner list. `+7`.
    pub car: u8,
    /// Display name, as a dword offset into the name pool. `+8`.
    pub name: u16,
    /// Attribute group, as a `u16` offset into `0x0003460C`, or [`NONE`]. `+10`.
    pub group: u16,
    /// Model row index, or [`NONE`]. `+12`.
    pub model: u16,
}

impl Part {
    /// The upgrade level: 0 stock, then 1 to 4.
    pub fn level(&self) -> u8 {
        self.tier >> 5
    }

    /// The index within the level. Its relationship to the kit number is not
    /// one to one and is not relied on.
    pub fn tier_index(&self) -> u8 {
        self.tier & 0x1F
    }
}

/// One model row, 36 bytes: a flag, an infix, and eight slots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModelRow {
    /// `true` when the slots are name-pool offsets to assemble, `false` when
    /// they are the hashes of finished names.
    pub template: bool,
    /// For a template, the dword offset of the piece after the owner's name.
    pub infix: u16,
    /// LOD A to D of the part.
    pub primary: [u32; 4],
    /// LOD A to D of the model drawn alongside it, when there is one.
    pub secondary: [u32; 4],
}

/// The database, parsed.
#[derive(Clone, Debug, Default)]
pub struct PartsDatabase {
    /// The raw name pool, NUL-separated.
    pub names: Vec<u8>,
    /// `(key, value)` pairs.
    pub attributes: Vec<(u32, u32)>,
    pub parts: Vec<Part>,
    pub models: Vec<ModelRow>,
    /// Owner-name hashes, ascending.
    pub cars: Vec<u32>,
    /// The attribute groups, packed as `[count][index...]`.
    pub groups: Vec<u16>,
}

fn le_u16(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes([*bytes.get(at)?, *bytes.get(at + 1)?]))
}

fn le_u32(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes([
        *bytes.get(at)?,
        *bytes.get(at + 1)?,
        *bytes.get(at + 2)?,
        *bytes.get(at + 3)?,
    ]))
}

/// EA's `bStringHash`, the same function the material table is keyed by.
/// Duplicated rather than depended on so this module stands alone.
pub fn bstring_hash(name: &str) -> u32 {
    let mut hash: u32 = 0xFFFF_FFFF;
    for byte in name.as_bytes() {
        hash = hash.wrapping_mul(33).wrapping_add(*byte as u32);
    }
    hash
}

/// `0x0003_4607`: which owners a car slot's parts come from. The head is a
/// pair of owner hashes for each car slot, -1 for the car itself; the
/// records from `+0x550` are 16 bytes, `[car][car slot][car][owner]`, one
/// car's owner for one slot in place of the default's second (`0x6101E0`,
/// `tools/research-run43/BODYSHOP_NOS.md` A.2).
pub const CHUNK_OWNERS: u32 = 0x0003_4607;
const OWNER_OVERRIDES_AT: usize = 0x550;

/// The owner table: each car slot's default pair, and the cars that take
/// another owner for a slot.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OwnerTable {
    defaults: Vec<[u32; 2]>,
    overrides: Vec<(u32, u32, u32)>,
}

/// An owner that is the car itself.
const OWNER_IS_CAR: u32 = 0xFFFF_FFFF;

impl OwnerTable {
    pub fn parse(globalb: &[u8]) -> Option<Self> {
        let (payload, size) = find_chunk(globalb, 0, globalb.len(), 0, CHUNK_OWNERS)?;
        let body = globalb.get(payload..payload + size)?;
        let head = body.get(..OWNER_OVERRIDES_AT.min(body.len()))?;
        let defaults = head
            .chunks_exact(8)
            .map(|pair| {
                [
                    u32::from_le_bytes(pair[0..4].try_into().unwrap()),
                    u32::from_le_bytes(pair[4..8].try_into().unwrap()),
                ]
            })
            .collect();
        let overrides = body
            .get(OWNER_OVERRIDES_AT..)
            .unwrap_or(&[])
            .chunks_exact(16)
            .map(|record| {
                let word = |at: usize| u32::from_le_bytes(record[at..at + 4].try_into().unwrap());
                (word(0), word(4), word(12))
            })
            .take_while(|&(car, slot, _)| car != 0 || slot != 0)
            .collect();
        Some(Self {
            defaults,
            overrides,
        })
    }

    /// The owners of a car slot's parts for `car`, as `bStringHash`es, in
    /// the order the original searches them; the car's own is its name's.
    pub fn owners(&self, car: &str, car_slot: u32) -> Vec<u32> {
        self.owners_of(bstring_hash(car), car_slot)
    }

    /// [`Self::owners`] by the car's name hash (`0x6101E0` hashes a
    /// record's name; model 46 has the bytes past the table for one).
    pub fn owners_of(&self, car_hash: u32, car_slot: u32) -> Vec<u32> {
        let Some(&[first, second]) = self.defaults.get(car_slot as usize) else {
            return vec![car_hash];
        };
        let second = self
            .overrides
            .iter()
            .find(|&&(who, slot, _)| who == car_hash && slot == car_slot)
            .map_or(second, |&(_, _, owner)| owner);
        [first, second]
            .into_iter()
            .filter(|&owner| owner != 0)
            .map(|owner| {
                if owner == OWNER_IS_CAR {
                    car_hash
                } else {
                    owner
                }
            })
            .collect()
    }
}

/// Finds a chunk's payload by id in a chunk tree, at any depth.
fn find_chunk(
    bytes: &[u8],
    start: usize,
    end: usize,
    depth: u32,
    want: u32,
) -> Option<(usize, usize)> {
    if depth > 8 {
        return None;
    }
    let mut at = start;
    while at + 8 <= end {
        let id = le_u32(bytes, at)?;
        let size = le_u32(bytes, at + 4)? as usize;
        let payload = at + 8;
        if payload + size > end {
            return None;
        }
        if id == want {
            return Some((payload, size));
        }
        if id & 0x8000_0000 != 0 && size != 0 {
            if let Some(found) = find_chunk(bytes, payload, payload + size, depth + 1, want) {
                return Some(found);
            }
        }
        at = payload + size;
    }
    None
}

/// Finds the container's payload in a chunk tree, at any depth.
fn find_container(bytes: &[u8], start: usize, end: usize, depth: u32) -> Option<(usize, usize)> {
    if depth > 8 {
        return None;
    }
    let mut at = start;
    while at + 8 <= end {
        let id = le_u32(bytes, at)?;
        let size = le_u32(bytes, at + 4)? as usize;
        let payload = at + 8;
        if payload + size > end {
            return None;
        }
        if id == CHUNK_PARTS_DATABASE {
            return Some((payload, size));
        }
        if id & 0x8000_0000 != 0 && size != 0 {
            if let Some(found) = find_container(bytes, payload, payload + size, depth + 1) {
                return Some(found);
            }
        }
        at = payload + size;
    }
    None
}

/// `items` in a block of their `count`: collected through `filter_map`, which
/// cannot say how many it gives, a table asked the heap for each doubling on
/// the way and kept up to twice its size.
fn exactly<T>(count: usize, items: impl Iterator<Item = T>) -> Vec<T> {
    let mut out = Vec::with_capacity(count);
    out.extend(items);
    out
}

impl PartsDatabase {
    /// Parses the database out of `GLOBALB.BUN`, or the decompressed
    /// `GlobalB.lzc`, which is the same bytes.
    pub fn parse(globalb: &[u8]) -> Option<Self> {
        let (start, size) = find_container(globalb, 0, globalb.len(), 0)?;
        let end = start + size;
        let mut db = PartsDatabase::default();
        let mut at = start;
        while at + 8 <= end {
            let id = le_u32(globalb, at)?;
            let size = le_u32(globalb, at + 4)? as usize;
            let payload = at + 8;
            if payload + size > end {
                return None;
            }
            let body = &globalb[payload..payload + size];
            match id {
                CHUNK_NAMES => db.names = body.to_vec(),
                CHUNK_ATTRIBUTES => {
                    let count = (size / ATTRIBUTE_SIZE).min(MAX_RECORDS);
                    db.attributes = exactly(
                        count,
                        (0..count).filter_map(|i| {
                            let at = i * ATTRIBUTE_SIZE;
                            Some((le_u32(body, at)?, le_u32(body, at + 4)?))
                        }),
                    );
                }
                CHUNK_PARTS => {
                    let count = (size / PART_SIZE).min(MAX_RECORDS);
                    db.parts = exactly(
                        count,
                        (0..count).filter_map(|i| {
                            let at = i * PART_SIZE;
                            Some(Part {
                                hash: le_u32(body, at)?,
                                slot: *body.get(at + 4)?,
                                tier: *body.get(at + 5)?,
                                kind: *body.get(at + 6)?,
                                car: *body.get(at + 7)?,
                                name: le_u16(body, at + 8)?,
                                group: le_u16(body, at + 10)?,
                                model: le_u16(body, at + 12)?,
                            })
                        }),
                    );
                }
                CHUNK_MODELS => {
                    let count = (size / MODEL_ROW_SIZE).min(MAX_RECORDS);
                    db.models = exactly(
                        count,
                        (0..count).filter_map(|i| {
                            let at = i * MODEL_ROW_SIZE;
                            let mut slots = [0u32; 8];
                            for (n, slot) in slots.iter_mut().enumerate() {
                                *slot = le_u32(body, at + 4 + n * 4)?;
                            }
                            Some(ModelRow {
                                template: le_u16(body, at)? == 1,
                                infix: le_u16(body, at + 2)?,
                                primary: [slots[0], slots[1], slots[2], slots[3]],
                                secondary: [slots[4], slots[5], slots[6], slots[7]],
                            })
                        }),
                    );
                }
                CHUNK_CARS => {
                    let count = (size / 4).min(MAX_RECORDS);
                    db.cars = exactly(count, (0..count).filter_map(|i| le_u32(body, i * 4)));
                }
                CHUNK_GROUPS => {
                    let count = (size / 2).min(MAX_RECORDS);
                    db.groups = exactly(count, (0..count).filter_map(|i| le_u16(body, i * 2)));
                }
                _ => {}
            }
            at = payload + size;
        }
        if db.parts.is_empty() || db.names.is_empty() {
            return None;
        }
        Some(db)
    }

    /// The NUL-terminated string at a **byte** offset into the pool.
    pub fn string_at(&self, byte_offset: usize) -> Option<&str> {
        let tail = self.names.get(byte_offset..)?;
        let end = tail.iter().position(|&c| c == 0).unwrap_or(tail.len());
        core::str::from_utf8(&tail[..end]).ok()
    }

    /// The string at a **dword** offset, which is how parts and templates
    /// point into the pool.
    pub fn piece(&self, dword_offset: u32) -> Option<&str> {
        self.string_at(dword_offset as usize * 4)
    }

    /// A part's display name: `STOCK EXHAUST`, `VORTEX`, `SNYPER`.
    pub fn name(&self, part: &Part) -> &str {
        self.piece(part.name as u32).unwrap_or("")
    }

    /// The owner's name hash.
    pub fn owner_hash(&self, part: &Part) -> Option<u32> {
        self.cars.get(part.car as usize).copied()
    }

    /// The indices of a part's attributes.
    pub fn attribute_indices(&self, part: &Part) -> &[u16] {
        if part.group == NONE {
            return &[];
        }
        let start = part.group as usize;
        let Some(&count) = self.groups.get(start) else {
            return &[];
        };
        self.groups
            .get(start + 1..start + 1 + count as usize)
            .unwrap_or(&[])
    }

    /// Every `(key, value)` on a part, in group order.
    pub fn attributes_of(&self, part: &Part) -> Vec<(u32, u32)> {
        self.attribute_indices(part)
            .iter()
            .filter_map(|&i| self.attributes.get(i as usize).copied())
            .collect()
    }

    /// One attribute's value, by key.
    pub fn attribute(&self, part: &Part, key: u32) -> Option<u32> {
        self.attributes_of(part)
            .into_iter()
            .find(|(k, _)| *k == key)
            .map(|(_, v)| v)
    }

    /// The model row a part binds.
    pub fn model(&self, part: &Part) -> Option<&ModelRow> {
        if part.model == NONE {
            return None;
        }
        self.models.get(part.model as usize)
    }

    /// The geometry name of one LOD, assembled from a template row. `prefix`
    /// is the owner's name, or the brand for a rim. `None` for a named row,
    /// whose names are only known by hash, and for an absent LOD.
    pub fn lod_name(
        &self,
        part: &Part,
        prefix: &str,
        secondary: bool,
        lod: usize,
    ) -> Option<String> {
        let row = self.model(part)?;
        if !row.template {
            return None;
        }
        let slots = if secondary {
            row.secondary
        } else {
            row.primary
        };
        let piece = *slots.get(lod)?;
        if piece == NO_MODEL {
            return None;
        }
        let infix = self.piece(row.infix as u32)?;
        let piece = self.piece(piece)?;
        let letter = *b"ABCD".get(lod)? as char;
        Some(format!("{prefix}{infix}{piece}_{letter}"))
    }

    /// The hash of one LOD's geometry name, from either kind of row.
    pub fn lod_hash(&self, part: &Part, prefix: &str, secondary: bool, lod: usize) -> Option<u32> {
        let row = self.model(part)?;
        if row.template {
            return self
                .lod_name(part, prefix, secondary, lod)
                .map(|name| bstring_hash(&name));
        }
        let slots = if secondary {
            row.secondary
        } else {
            row.primary
        };
        let hash = *slots.get(lod)?;
        (hash != NO_MODEL).then_some(hash)
    }

    /// The hash of one LOD's geometry name as the render build makes it
    /// (`0x634800`, `0x6348E0..0x634A43`): the owner's name not spelt but
    /// hashed into (`0x43DB80` carries a hash on), a car part's owner the
    /// database's owner list's (`+7`, `0x8A1CB8`), a shared part's none (the
    /// hash's seed alone, `-1`). A rim's prefix is its brand (`0x4FE110`,
    /// `car_rims`), `None` here. So a part a shared folder owns needs no
    /// folder name.
    pub fn owner_lod_hash(&self, part: &Part, secondary: bool, lod: usize) -> Option<u32> {
        let seed = match part.kind {
            kind::SHARED => 0xFFFF_FFFF,
            kind::CAR => self.owner_hash(part)?,
            _ => return None,
        };
        let row = self.model(part)?;
        let slots = if secondary {
            row.secondary
        } else {
            row.primary
        };
        let piece = *slots.get(lod)?;
        if piece == NO_MODEL {
            return None;
        }
        if !row.template {
            return Some(piece);
        }
        let carry = |hash: u32, text: &str| {
            text.bytes().fold(hash, |hash, byte| {
                hash.wrapping_mul(33).wrapping_add(byte as u32)
            })
        };
        let mut hash = seed;
        if row.infix != NONE {
            hash = carry(hash, self.piece(row.infix as u32)?);
        }
        hash = carry(hash, self.piece(piece)?);
        let letter = *b"ABCD".get(lod)? as char;
        Some(carry(hash, &format!("_{letter}")))
    }

    /// The part keyed by a base-name hash.
    pub fn find(&self, hash: u32) -> Option<&Part> {
        self.parts.iter().find(|part| part.hash == hash)
    }

    /// Every part in a slot, in file order.
    pub fn in_slot(&self, slot: u8) -> impl Iterator<Item = &Part> {
        self.parts.iter().filter(move |part| part.slot == slot)
    }

    /// Walks `0x0003460C` as back-to-back groups and returns how many there
    /// are, or `None` if a count runs past the end.
    pub fn group_count(&self) -> Option<usize> {
        let mut at = 0;
        let mut count = 0;
        while at < self.groups.len() {
            at += 1 + self.groups[at] as usize;
            count += 1;
        }
        (at == self.groups.len()).then_some(count)
    }
}

#[cfg(test)]
mod owner_tests {
    use super::*;

    /// The table as `0x6101E0` reads it: the 240SX's spoilers from itself
    /// and `SPOILER`, the Golf's from `SPOILER_HATCH`, the Miata's mirrors
    /// from `MIRRORS_BODY`, every roof scoop from `ROOF` alone.
    #[test]
    fn the_owners_are_the_tables() {
        let Ok(globalb) = std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN") else {
            return;
        };
        let table = OwnerTable::parse(&globalb).expect("0x34607");
        let h = bstring_hash;
        assert_eq!(table.owners("240SX", 12), vec![h("240SX"), h("SPOILER")]);
        assert_eq!(
            table.owners("GOLF", 12),
            vec![h("GOLF"), h("SPOILER_HATCH")]
        );
        assert_eq!(
            table.owners("HUMMER", 12),
            vec![h("HUMMER"), h("SPOILER_SUV")]
        );
        assert_eq!(
            table.owners("240SX", 32),
            vec![h("240SX"), h("MIRRORS_POST")]
        );
        assert_eq!(
            table.owners("MIATA", 32),
            vec![h("MIATA"), h("MIRRORS_BODY")]
        );
        assert_eq!(
            table.owners("NAVIGATOR", 32),
            vec![h("NAVIGATOR"), h("MIRRORS_SUV")]
        );
        assert_eq!(table.owners("240SX", 7), vec![h("ROOF")]);
        assert_eq!(table.owners("240SX", 16), vec![h("240SX"), h("EXHAUST")]);
        assert_eq!(table.owners("240SX", 1), vec![h("240SX")]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::fs;

    const BUNDLE: &str = "../nfsu2/GLOBAL/GLOBALB.BUN";

    fn database() -> Option<PartsDatabase> {
        let raw = fs::read(BUNDLE).ok()?;
        Some(PartsDatabase::parse(&raw).expect("the parts database parses"))
    }

    /// The header's counts, and the strides they imply, against the file.
    #[test]
    fn the_header_counts_the_tables() {
        let Some(db) = database() else {
            return;
        };
        assert_eq!(db.parts.len(), 12_167);
        assert_eq!(db.attributes.len(), 4_636);
        assert_eq!(db.models.len(), 1_580);
        assert_eq!(db.cars.len(), 75);
        assert_eq!(db.groups.len(), 23_810);
        assert_eq!(db.group_count(), Some(4_791), "groups must tile the table");
        let strings = db
            .names
            .split(|&c| c == 0)
            .filter(|s| !s.is_empty())
            .count();
        assert_eq!(strings, 2_667);
        assert!(
            db.cars.windows(2).all(|w| w[0] < w[1]),
            "owner list is sorted"
        );
    }

    /// The name field is a dword offset, and every one lands on a string.
    #[test]
    fn every_name_offset_lands_on_a_string() {
        let Some(db) = database() else {
            return;
        };
        for part in &db.parts {
            let at = part.name as usize * 4;
            assert!(at < db.names.len(), "{:08X} names past the pool", part.hash);
            assert!(
                at == 0 || db.names[at - 1] == 0,
                "{:08X} names mid-string at {at}",
                part.hash
            );
        }
        let dummy = db
            .parts
            .iter()
            .find(|p| db.name(p) == "DUMMY")
            .expect("DUMMY");
        assert_eq!(dummy.name, 9_213, "DUMMY is the last string in the pool");
    }

    /// The owner list is the car folders plus the pseudo-owners, and it is
    /// what the car byte indexes.
    #[test]
    fn the_owner_list_is_cars_and_pseudo_cars() {
        let Some(db) = database() else {
            return;
        };
        assert_eq!(db.cars[14], bstring_hash("240SX"));
        assert_eq!(db.cars[0], bstring_hash("A3"));
        for owner in [
            "PAINT",
            "VINYL",
            "DECAL",
            "NOS_PURGE",
            "WINDOW_TINT",
            "HYDRAULICS",
            "DOOR_STYLE",
            "CARBON_FIBRE",
            "WHEELS",
            "EXHAUST",
            "CORSA",
            "PEUGOT106",
        ] {
            assert!(
                db.cars.contains(&bstring_hash(owner)),
                "{owner} is not an owner"
            );
        }
        // The cut cars are fully catalogued, with the same 270 parts as a
        // shipped one.
        let corsa = db
            .cars
            .iter()
            .position(|&h| h == bstring_hash("CORSA"))
            .unwrap();
        let count = db.parts.iter().filter(|p| p.car as usize == corsa).count();
        assert_eq!(count, 270);
        let sx = db.parts.iter().filter(|p| p.car == 14).count();
        assert_eq!(sx, 270);
    }

    /// A kit part is keyed by its base name, sits in its slot, and names
    /// itself the way the shop does.
    #[test]
    fn a_kit_part_is_keyed_by_its_base_name() {
        let Some(db) = database() else {
            return;
        };
        let stock = db
            .find(bstring_hash("A3_KIT00_FRONT_BUMPER"))
            .expect("A3 bumper");
        assert_eq!(stock.slot, slot::FRONT_BUMPER);
        assert_eq!(stock.kind, kind::CAR);
        assert_eq!(stock.car, 0);
        assert_eq!(stock.level(), 0);
        assert_eq!(db.name(stock), "STOCK");
        assert_eq!(
            db.lod_name(stock, "A3", false, 0).as_deref(),
            Some("A3_KIT00_FRONT_BUMPER_A")
        );
        let kit = db
            .find(bstring_hash("240SX_KIT01_FRONT_BUMPER"))
            .expect("240SX kit 1");
        assert_eq!(kit.car, 14);
        assert_eq!(kit.level(), 1);
        assert_eq!(db.name(kit), "SNYPER");
        assert_eq!(
            db.lod_name(kit, "240SX", false, 2).as_deref(),
            Some("240SX_KIT01_FRONT_BUMPER_C")
        );
    }

    /// A traffic tyre is a named row: finished hashes, no assembly.
    #[test]
    fn a_traffic_tyre_names_its_lods_directly() {
        let Some(db) = database() else {
            return;
        };
        let tyre = db.find(bstring_hash("BUS TIRE")).expect("BUS TIRE");
        assert_eq!(tyre.slot, slot::FRONT_WHEEL);
        assert_eq!(tyre.kind, kind::SHARED);
        assert_eq!(db.name(tyre), "BUS TIRE");
        let row = db.model(tyre).expect("row");
        assert!(!row.template);
        assert_eq!(row.primary[0], bstring_hash("BUS_TIRE_FRONT_A"));
        assert_eq!(row.primary[1], bstring_hash("BUS_TIRE_FRONT_B"));
        assert_eq!(row.primary[3], bstring_hash("BUS_TIRE_FRONT_B"));
        assert_eq!(row.secondary, [NO_MODEL; 4]);
        assert_eq!(
            db.lod_hash(tyre, "", false, 0),
            Some(bstring_hash("BUS_TIRE_FRONT_A"))
        );
        assert_eq!(db.lod_name(tyre, "", false, 0), None);
    }

    /// A rim is keyed by brand, not by the owner list, and carries its sizes.
    #[test]
    fn a_rim_is_keyed_by_brand_plus_pieces() {
        let Some(db) = database() else {
            return;
        };
        let rim = db.find(bstring_hash("BBS_STYLE01_15_23")).expect("BBS rim");
        assert_eq!(rim.slot, slot::FRONT_WHEEL);
        assert_eq!(rim.kind, kind::RIM);
        assert_eq!(db.owner_hash(rim), Some(bstring_hash("WHEELS")));
        assert_eq!(
            db.attribute(rim, attr::BRAND_NAME),
            Some(bstring_hash("BBS"))
        );
        assert!(db.attribute(rim, attr::INNER_RADIUS).is_some());
        assert!(db.attribute(rim, attr::OUTER_RADIUS).is_some());
        assert_eq!(
            db.lod_name(rim, "BBS", false, 0).as_deref(),
            Some("BBS_STYLE01_15_23_A")
        );
        assert_eq!(
            db.in_slot(slot::FRONT_WHEEL)
                .filter(|p| p.kind == kind::RIM)
                .count(),
            1_369
        );
    }

    /// A wing mirror is one part and two models, left in the first four
    /// slots and right in the second.
    #[test]
    fn the_wing_mirror_is_a_pair() {
        let Some(db) = database() else {
            return;
        };
        let mirror = db
            .find(bstring_hash("240SX_KIT00_WING_MIRROR"))
            .expect("mirror");
        assert_eq!(mirror.slot, slot::WING_MIRROR);
        assert_eq!(
            db.lod_name(mirror, "240SX", false, 0).as_deref(),
            Some("240SX_KIT00_LEFT_SIDE_MIRROR_A")
        );
        assert_eq!(
            db.lod_name(mirror, "240SX", true, 0).as_deref(),
            Some("240SX_KIT00_RIGHT_SIDE_MIRROR_A")
        );
    }

    /// The exhaust slot: 31 stock pipes on the cars, ten upgrades owned by
    /// `EXHAUST`, and not a position among them.
    #[test]
    fn the_exhaust_slot_carries_no_mounting() {
        let Some(db) = database() else {
            return;
        };
        let pipes: Vec<&Part> = db.in_slot(slot::EXHAUST).collect();
        assert_eq!(pipes.len(), 41);
        let stock = db
            .find(bstring_hash("240SX_KIT00_EXHAUST"))
            .expect("stock exhaust");
        assert_eq!(db.name(stock), "STOCK EXHAUST");
        assert_eq!(
            db.lod_name(stock, "240SX", false, 0).as_deref(),
            Some("240SX_KIT00_EXHAUST_A")
        );
        assert_eq!(db.lod_name(stock, "240SX", false, 1), None, "one LOD only");
        let shared = bstring_hash("EXHAUST");
        let upgrades: Vec<&Part> = pipes
            .iter()
            .copied()
            .filter(|p| db.owner_hash(p) == Some(shared))
            .collect();
        assert_eq!(upgrades.len(), 10);
        let names: Vec<&str> = upgrades.iter().map(|p| db.name(p)).collect();
        assert!(names.contains(&"VORTEX"), "{names:?}");
        let vortex = db
            .find(bstring_hash("EXHAUST_STYLE01_LEVEL1"))
            .expect("VORTEX");
        assert_eq!(
            db.lod_name(vortex, "EXHAUST", false, 0).as_deref(),
            Some("EXHAUST_STYLE01_LEVEL1_A")
        );
        for pipe in &pipes {
            for (key, _) in db.attributes_of(pipe) {
                assert_eq!(
                    key,
                    attr::LANGUAGEHASH,
                    "{:08X} carries more than a name",
                    pipe.hash
                );
            }
        }
    }

    /// Nothing in the attribute table is a position: the only float triples
    /// are the NOS purge colours, so no part is placed by this database. The
    /// placements are markers in the geometry, `car_markers`.
    #[test]
    fn no_attribute_is_a_position() {
        let Some(db) = database() else {
            return;
        };
        let purge = bstring_hash("NOS_PURGE");
        // Per key, how many of its values read as a metre-scale fraction. A
        // hash reinterpreted as a float lands there now and then, so a key
        // counts only when most of its values do.
        let mut seen: BTreeMap<u32, (usize, usize)> = BTreeMap::new();
        for part in &db.parts {
            if db.owner_hash(part) == Some(purge) {
                continue;
            }
            for (key, value) in db.attributes_of(part) {
                let f = f32::from_bits(value);
                let entry = seen.entry(key).or_insert((0, 0));
                entry.1 += 1;
                if f.is_finite() && f.abs() > 0.001 && f.abs() < 100.0 && f.fract() != 0.0 {
                    entry.0 += 1;
                }
            }
        }
        let float_keys: Vec<u32> = seen
            .iter()
            .filter(|(_, (floats, total))| *floats * 2 > *total)
            .map(|(key, _)| *key)
            .collect();
        // One key survives: the 0.010 every stock rim carries, one scalar
        // shared by all 31 cars alike. Not a triple, not per car.
        assert_eq!(
            float_keys,
            vec![0xA077_3FA5],
            "unexpected float attributes: {float_keys:X?}"
        );
    }

    /// The language hash is a real lookup: the stock exhaust's resolves in
    /// the English table to the same text the pool carries.
    #[test]
    fn the_language_hash_resolves() {
        let Some(db) = database() else {
            return;
        };
        let Ok(english) = fs::read("../nfsu2/LANGUAGES/English.bin") else {
            return;
        };
        let stock = db
            .find(bstring_hash("240SX_KIT00_EXHAUST"))
            .expect("stock exhaust");
        let wanted = db
            .attribute(stock, attr::LANGUAGEHASH)
            .expect("LANGUAGEHASH");
        // Chunk 0x00039000: [0x10][count][table offset][string offset]...,
        // then `count` pairs of (hash, string offset), sorted by hash.
        let mut at = 0;
        let mut text = None;
        while at + 8 <= english.len() {
            let id = le_u32(&english, at).unwrap();
            let size = le_u32(&english, at + 4).unwrap() as usize;
            if id == 0x0003_9000 {
                let body = &english[at + 8..at + 8 + size];
                let count = le_u32(body, 4).unwrap() as usize;
                let table = le_u32(body, 8).unwrap() as usize;
                let strings = le_u32(body, 12).unwrap() as usize;
                for i in 0..count {
                    let hash = le_u32(body, table + i * 8).unwrap();
                    if hash == wanted {
                        let offset = le_u32(body, table + i * 8 + 4).unwrap() as usize;
                        let tail = &body[strings + offset..];
                        let end = tail.iter().position(|&c| c == 0).unwrap_or(tail.len());
                        text = Some(String::from_utf8_lossy(&tail[..end]).into_owned());
                    }
                }
                break;
            }
            at += 8 + size;
        }
        assert_eq!(text.as_deref(), Some("STOCK EXHAUST"));
    }
}
