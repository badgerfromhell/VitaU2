//! The original's breakable props: what each kind is made of, and where each
//! one stands.
//!
//! Two chunks, read out of `SPEED2.EXE`'s handling of them and decoded from
//! the install (see `tools/smokeables/` and the worklog's "Item 45: how the
//! original breaks a prop"):
//!
//! - **`0x00034026` in `L4RA.BUN`**: 79 prop models of 256 bytes, each a
//!   name, its key (`bStringHash` of the name), mass in tonnes at `+0x20`,
//!   an inertia tensor at `+0x30` (diagonal at `+0x30`, `+0x44`, `+0x58`),
//!   the centre of mass at `+0xB0`, a lifetime at `+0xC0`, an anchor at
//!   `+0xC4`, restitution at `+0xCC`, a sound material at `+0xDC` and
//!   friction at `+0xE0`.
//! - **`0x00034027` in `STREAML4RA.BUN`**: one pack per section that has any,
//!   a 16-byte header naming the section and its count, then 0x70-byte
//!   spawners: the model key, the index of the scenery override that names
//!   the placed instance, the scenery solid's hash, a world AABB and a
//!   matrix. 514 over 112 sections.
//!
//! **Only the 514 break.** `SMOKEABLE` has 601 members, and the other 87 have
//! no spawner and stay static scenery in the original: 34 median sign poles,
//! patio tables, benches, signs and one garbage can. So the breakable test is
//! "has a spawner", not "is in the group".

use crate::scenery_groups::SceneryGroups;
use std::collections::HashMap;

pub const MODELS_CHUNK: u32 = 0x0003_4026;
pub const SPAWNERS_CHUNK: u32 = 0x0003_4027;
const MODEL_BYTES: usize = 0x100;
const SPAWNER_BYTES: usize = 0x70;
const PACK_HEADER_BYTES: usize = 0x10;

/// One kind of breakable prop.
#[derive(Clone, Debug, PartialEq)]
pub struct PropModel {
    pub key: u32,
    pub name: String,
    /// Tonnes, as the rest of the engine.
    pub mass: f32,
    /// The inertia tensor's diagonal, about the model's own axes.
    pub inertia: [f32; 3],
    /// In the model's own frame.
    pub centre_of_mass: [f32; 3],
    /// Seconds a struck prop lasts before it is deleted; 0 keeps it.
    pub lifetime: f32,
    /// The impulse it takes to tear the prop loose; below it the prop is a
    /// wall. 0 for a free prop.
    pub anchor: f32,
    pub restitution: f32,
    pub friction: f32,
    /// `bStringHash` of the sound material's name.
    pub material: u32,
    /// `+0xD4`: its collision surface's name hash (`0x5B0E30` makes it the
    /// surface table's row by `0x5D7B50`; item 211's sparks).
    pub surface: u32,
    /// `+0x84`, `+0x88`: the effect groups' name hashes it fires when its
    /// anchor gives (`0x5A8D50`) and at its first strike (`0x5ADF90`), 0
    /// for none: `BARREL_WATERA` for a crash barrel, `GLASSWALLA` for a
    /// greenhouse door.
    pub torn_effect: u32,
    pub struck_effect: u32,
}

/// One placed breakable prop.
#[derive(Clone, Debug, PartialEq)]
pub struct Spawner {
    pub model_key: u32,
    /// Index into `0x34107`'s overrides, which name the placed instance.
    pub override_index: u16,
    pub solid_hash: u32,
    pub aabb_min: [f32; 3],
    pub aabb_max: [f32; 3],
    /// Row-major, translation in the last row.
    pub matrix: [[f32; 4]; 4],
}

/// A breakable prop as the cook emits it: which model, the placed instance
/// it came from, that instance's frame, and the prop's extent in the frame.
/// Its faces are the record's batches that carry its index.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CookedProp {
    pub model_key: u32,
    pub section: u16,
    pub instance: u16,
    /// Where the instance stands and its axes, as `world_scene` places it: a
    /// local point `q` is at `origin + q[0] * axes[0] + q[1] * axes[1] +
    /// q[2] * axes[2]`.
    pub origin: [f32; 3],
    pub axes: [[f32; 3]; 3],
    /// The prop's faces, in that frame.
    pub local_min: [f32; 3],
    pub local_max: [f32; 3],
}

impl CookedProp {
    /// A world point in the prop's own frame.
    pub fn local(&self, point: [f32; 3]) -> [f32; 3] {
        let offset = [
            point[0] - self.origin[0],
            point[1] - self.origin[1],
            point[2] - self.origin[2],
        ];
        std::array::from_fn(|axis| {
            let direction = self.axes[axis];
            let length_squared = direction[0] * direction[0]
                + direction[1] * direction[1]
                + direction[2] * direction[2];
            if length_squared <= 1.0e-12 {
                0.0
            } else {
                (offset[0] * direction[0] + offset[1] * direction[1] + offset[2] * direction[2])
                    / length_squared
            }
        })
    }

    /// Whether any face made it into the prop.
    pub fn has_extent(&self) -> bool {
        (0..3).all(|axis| self.local_min[axis] <= self.local_max[axis])
    }
}

/// Every chunk with `id` anywhere in `bytes`, containers opened.
fn find_chunks(bytes: &[u8], id: u32) -> Vec<&[u8]> {
    fn walk<'a>(bytes: &'a [u8], id: u32, found: &mut Vec<&'a [u8]>) {
        let mut at = 0usize;
        while at + 8 <= bytes.len() {
            let chunk = u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
            let size = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().unwrap()) as usize;
            let Some(end) = (at + 8).checked_add(size).filter(|&end| end <= bytes.len()) else {
                return;
            };
            let body = &bytes[at + 8..end];
            if chunk == id {
                found.push(body);
            } else if chunk & 0x8000_0000 != 0 {
                walk(body, id, found);
            }
            at = end;
        }
    }
    let mut found = Vec::new();
    walk(bytes, id, &mut found);
    found
}

fn f32_at(bytes: &[u8], at: usize) -> f32 {
    f32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn u16_at(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(bytes[at..at + 2].try_into().unwrap())
}

/// The 79 prop models out of `L4RA.BUN`'s bytes. The chunk's payload is
/// aligned to 16 bytes in the file, so it starts with a few bytes of
/// padding; the records are whatever 256-byte rows fill the rest.
pub fn parse_models(l4ra: &[u8]) -> Result<Vec<PropModel>, String> {
    let body = find_chunks(l4ra, MODELS_CHUNK)
        .into_iter()
        .next()
        .ok_or("L4RA.BUN has no 0x34026 prop models")?;
    let pad = body.len() % MODEL_BYTES;
    if pad >= 16 {
        return Err(format!(
            "0x34026 is {} bytes, not 256-byte records",
            body.len()
        ));
    }
    Ok(body[pad..]
        .chunks_exact(MODEL_BYTES)
        .map(|record| {
            let name_bytes = &record[0x08..0x20];
            let end = name_bytes.iter().position(|&b| b == 0).unwrap_or(24);
            PropModel {
                key: u32_at(record, 0x80),
                name: String::from_utf8_lossy(&name_bytes[..end]).into_owned(),
                mass: f32_at(record, 0x20),
                inertia: [
                    f32_at(record, 0x30),
                    f32_at(record, 0x44),
                    f32_at(record, 0x58),
                ],
                centre_of_mass: [
                    f32_at(record, 0xB0),
                    f32_at(record, 0xB4),
                    f32_at(record, 0xB8),
                ],
                lifetime: f32_at(record, 0xC0),
                anchor: f32_at(record, 0xC4),
                restitution: f32_at(record, 0xCC),
                friction: f32_at(record, 0xE0),
                material: u32_at(record, 0xDC),
                surface: u32_at(record, 0xD4),
                torn_effect: u32_at(record, 0x84),
                struck_effect: u32_at(record, 0x88),
            }
        })
        .collect())
}

/// The spawner packs anywhere in `bytes`, a section's or the whole file's,
/// with the section number each pack names.
///
/// A pack's payload is aligned in the file, so it too starts with padding;
/// the one of 0, 4, 8 or 12 bytes that makes the header's count agree with
/// the payload's length is the one taken.
pub fn parse_spawners(bytes: &[u8]) -> Vec<(u16, Spawner)> {
    let mut out = Vec::new();
    for body in find_chunks(bytes, SPAWNERS_CHUNK) {
        let Some(pad) = (0..16).step_by(4).find(|&pad| {
            body.len() >= pad + PACK_HEADER_BYTES && {
                let count = u16_at(body, pad + 12) as usize;
                body.len() == pad + PACK_HEADER_BYTES + count * SPAWNER_BYTES
            }
        }) else {
            continue;
        };
        let section = u16_at(body, pad + 8);
        let count = u16_at(body, pad + 12) as usize;
        for index in 0..count {
            let at = pad + PACK_HEADER_BYTES + index * SPAWNER_BYTES;
            let entry = &body[at..at + SPAWNER_BYTES];
            let vector = |from: usize| {
                [
                    f32_at(entry, from),
                    f32_at(entry, from + 4),
                    f32_at(entry, from + 8),
                ]
            };
            let mut matrix = [[0.0f32; 4]; 4];
            for (row, values) in matrix.iter_mut().enumerate() {
                for (column, value) in values.iter_mut().enumerate() {
                    *value = f32_at(entry, 0x30 + (row * 4 + column) * 4);
                }
            }
            out.push((
                section,
                Spawner {
                    model_key: u32_at(entry, 0x00),
                    override_index: u16_at(entry, 0x04),
                    solid_hash: u32_at(entry, 0x08),
                    aabb_min: vector(0x10),
                    aabb_max: vector(0x20),
                    matrix,
                },
            ));
        }
    }
    out
}

/// The placed instances that break, by section number and instance index.
#[derive(Clone, Debug, Default)]
pub struct Breakables(HashMap<(u16, u16), Spawner>);

impl Breakables {
    /// Each spawner resolved through the override it names, which is how the
    /// original finds the instance.
    ///
    /// The pack's own number is the streaming record's (124 for A24, whose
    /// bytes hold it) and the override's is the scenery section the region
    /// and `SMOKEABLE` use, 20 lower (104), for 512 of the 514. The other two
    /// name sections elsewhere. The override is the one to trust.
    pub fn resolve(spawners: Vec<(u16, Spawner)>, groups: &SceneryGroups) -> Self {
        let mut out = HashMap::new();
        for (_, spawner) in spawners {
            let Some(entry) = groups.overrides.get(spawner.override_index as usize) else {
                continue;
            };
            out.insert((entry.section, entry.instance), spawner);
        }
        Self(out)
    }

    pub fn spawner(&self, section_number: i32, instance_index: usize) -> Option<&Spawner> {
        let section = u16::try_from(section_number).ok()?;
        let instance = u16::try_from(instance_index).ok()?;
        self.0.get(&(section, instance))
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenery_groups::Override;

    fn chunk(id: u32, body: &[u8]) -> Vec<u8> {
        let mut out = id.to_le_bytes().to_vec();
        out.extend((body.len() as u32).to_le_bytes());
        out.extend(body);
        out
    }

    fn model(name: &str, key: u32, mass: f32, anchor: f32) -> Vec<u8> {
        let mut record = vec![0u8; MODEL_BYTES];
        record[0x08..0x08 + name.len()].copy_from_slice(name.as_bytes());
        record[0x20..0x24].copy_from_slice(&mass.to_le_bytes());
        record[0x30..0x34].copy_from_slice(&0.4f32.to_le_bytes());
        record[0x44..0x48].copy_from_slice(&0.5f32.to_le_bytes());
        record[0x58..0x5C].copy_from_slice(&0.3f32.to_le_bytes());
        record[0x80..0x84].copy_from_slice(&key.to_le_bytes());
        record[0xB8..0xBC].copy_from_slice(&0.95f32.to_le_bytes());
        record[0xC4..0xC8].copy_from_slice(&anchor.to_le_bytes());
        record[0xCC..0xD0].copy_from_slice(&0.1f32.to_le_bytes());
        record[0xE0..0xE4].copy_from_slice(&0.2f32.to_le_bytes());
        record
    }

    fn spawner(key: u32, override_index: u16, at: [f32; 3]) -> Vec<u8> {
        let mut entry = vec![0u8; SPAWNER_BYTES];
        entry[0..4].copy_from_slice(&key.to_le_bytes());
        entry[4..6].copy_from_slice(&override_index.to_le_bytes());
        for (axis, value) in at.iter().enumerate() {
            entry[0x10 + axis * 4..0x14 + axis * 4].copy_from_slice(&(value - 0.5).to_le_bytes());
            entry[0x20 + axis * 4..0x24 + axis * 4].copy_from_slice(&(value + 0.5).to_le_bytes());
            entry[0x60 + axis * 4..0x64 + axis * 4].copy_from_slice(&value.to_le_bytes());
        }
        for diagonal in 0..4 {
            let at = 0x30 + (diagonal * 4 + diagonal) * 4;
            entry[at..at + 4].copy_from_slice(&1.0f32.to_le_bytes());
        }
        entry
    }

    fn pack(pad: usize, section: u16, entries: &[Vec<u8>]) -> Vec<u8> {
        let mut body = vec![0u8; pad];
        body.extend([0u8; 8]);
        body.extend(section.to_le_bytes());
        body.extend(0u16.to_le_bytes());
        body.extend((entries.len() as u16).to_le_bytes());
        body.extend([0u8; 2]);
        for entry in entries {
            body.extend(entry);
        }
        chunk(SPAWNERS_CHUNK, &body)
    }

    /// A prop's frame maps a world point back to the local one it came from.
    #[test]
    fn a_prop_frame_inverts_its_placement() {
        let prop = CookedProp {
            model_key: 1,
            section: 2,
            instance: 3,
            origin: [10.0, -4.0, 2.0],
            // A quarter turn about z, scaled by 2 along the first axis.
            axes: [[0.0, 2.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
            local_min: [f32::INFINITY; 3],
            local_max: [f32::NEG_INFINITY; 3],
        };
        assert!(!prop.has_extent());
        let local = [0.5, 0.25, 1.5];
        let world = std::array::from_fn(|axis| {
            prop.origin[axis]
                + local[0] * prop.axes[0][axis]
                + local[1] * prop.axes[1][axis]
                + local[2] * prop.axes[2][axis]
        });
        let back = prop.local(world);
        for axis in 0..3 {
            assert!((back[axis] - local[axis]).abs() < 1.0e-5, "{back:?}");
        }
    }

    #[test]
    fn models_are_read_past_their_padding() {
        let mut body = vec![0u8; 8];
        body.extend(model("ZCS_Barrel_A", 0x7D0C_5A26, 0.9, 0.0));
        body.extend(model("CS_STREETSIGN_B", 0x1111_2222, 0.005, 0.2));
        let l4ra = chunk(0x8003_4000, &chunk(MODELS_CHUNK, &body));
        let models = parse_models(&l4ra).expect("models");
        assert_eq!(models.len(), 2);
        assert_eq!(models[0].name, "ZCS_Barrel_A");
        assert_eq!(models[0].key, 0x7D0C_5A26);
        assert_eq!(models[0].mass, 0.9);
        assert_eq!(models[0].inertia, [0.4, 0.5, 0.3]);
        assert_eq!(models[0].centre_of_mass, [0.0, 0.0, 0.95]);
        assert_eq!(models[1].anchor, 0.2);
    }

    #[test]
    fn spawners_resolve_to_the_instance_their_override_names() {
        let stream = [
            pack(
                8,
                124,
                &[
                    spawner(0xAA, 0, [10.0, 20.0, 3.0]),
                    spawner(0xBB, 1, [11.0, 20.0, 3.0]),
                ],
            ),
            pack(0, 321, &[spawner(0xAA, 2, [50.0, 60.0, 5.0])]),
        ]
        .concat();
        let spawners = parse_spawners(&chunk(0x8003_4100, &stream));
        assert_eq!(spawners.len(), 3);
        assert_eq!(spawners[2].0, 321);
        assert_eq!(spawners[0].1.matrix[3][..3], [10.0, 20.0, 3.0]);
        // The packs say 124 and 321, the streaming records; the overrides
        // name the scenery sections, 20 lower, as the install's do.
        let groups = SceneryGroups {
            overrides: vec![
                Override {
                    section: 104,
                    instance: 7,
                    exclude: 0,
                    extra: 1,
                },
                Override {
                    section: 104,
                    instance: 8,
                    exclude: 0,
                    extra: 1,
                },
                Override {
                    section: 301,
                    instance: 0,
                    exclude: 0,
                    extra: 1,
                },
            ],
            groups: Vec::new(),
        };
        let breakables = Breakables::resolve(spawners, &groups);
        assert_eq!(breakables.len(), 3);
        assert_eq!(breakables.spawner(104, 7).map(|s| s.model_key), Some(0xAA));
        assert_eq!(breakables.spawner(104, 8).map(|s| s.model_key), Some(0xBB));
        assert!(
            breakables.spawner(124, 7).is_none(),
            "the pack's number is not the section"
        );
        assert_eq!(breakables.spawner(301, 0).map(|s| s.aabb_max[2]), Some(5.5));
        assert!(breakables.spawner(-1, 0).is_none());
    }
}
