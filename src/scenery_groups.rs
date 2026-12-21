//! The original's scenery overrides and named groups, out of
//! `TRACKS/L4RA.BUN`.
//!
//! Two top-level chunks sit side by side:
//!
//! - `0x00034107`, the **overrides**: 8 bytes each, `u16` section number,
//!   `u16` instance index within that section's `0x00034103`, `u16` exclude
//!   flags and one more `u16` not yet named. 6,431 of them.
//! - `0x00034108`, the **groups**: an 8-byte node, a 32-byte name, a `u32`
//!   name hash, a `u32`, a `u32` count and that many `u16` override indices,
//!   padded to four bytes. 130 of them.
//!
//! The group that matters to the runtime is `SMOKEABLE`, 601 instances: the
//! props the executable's `VirginSmokeable`/`Smokeable` slot pools are for.
//! Crash barrels, garbage cans, median sign poles, warning and speed signs,
//! bumpers, patio furniture, benches, water barrels, the swinging
//! `XO_FenceF` gates. No light fixture of any kind is in it. It replaced a
//! list of names that disagreed with it in both directions (`scenerygroups`
//! prints both).
//!
//! **Membership is not what breaks.** Only the 514 members with a spawner in
//! `STREAML4RA.BUN` do (`smokeables`, simulated by `props` since v53); the
//! other 87 stand. v52 let all 601 pass through.
//!
//! The rest are per-race `BARRIERS_nnnn` and `PLAYER_BARRIERS_nnnn`, and
//! `FREE_ROAM` with its two stage-0 copies and the career's
//! `BARRIERS_CAREER0` to `4`, the original's per-mode visibility, which
//! `race_barriers` cooks apart and switches as world setup does (N21).

use std::collections::HashSet;

pub const OVERRIDES_CHUNK: u32 = 0x0003_4107;
pub const GROUPS_CHUNK: u32 = 0x0003_4108;
/// The breakable props.
pub const SMOKEABLE: &str = "SMOKEABLE";
/// The career's free-roam scenery: the 40 shop beams, the 11
/// `XO_SpotlightA` and three `XO_StreetPostA`. World setup (`0x578060`)
/// enables it in a career past stage 0; `0x5710A0` clears `0x10` in each
/// member's override and writes the override over the instance
/// (`0x5DB0E0`), as every section's load does for all its overrides
/// (`0x5DF920`..`0x5DFA4F`). All 6,431 overrides repeat their instance's own
/// flags (`tools/research-map-cars-shops/overrides.py`), so the switch is
/// the whole of what they change. `race_barriers` keeps it apart.
pub const FREE_ROAM: &str = "FREE_ROAM";

/// One scenery override: an instance, named by where it is placed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Override {
    pub section: u16,
    pub instance: u16,
    pub exclude: u16,
    pub extra: u16,
}

/// One named group of overrides.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub name: String,
    pub hash: u32,
    pub word: u32,
    pub members: Vec<u16>,
}

#[derive(Clone, Debug, Default)]
pub struct SceneryGroups {
    pub overrides: Vec<Override>,
    pub groups: Vec<Group>,
}

fn top_chunk(data: &[u8], id: u32) -> Option<&[u8]> {
    let mut at = 0usize;
    while at.checked_add(8)? <= data.len() {
        let chunk = u32::from_le_bytes(data[at..at + 4].try_into().ok()?);
        let size = u32::from_le_bytes(data[at + 4..at + 8].try_into().ok()?) as usize;
        let end = at.checked_add(8)?.checked_add(size)?;
        if end > data.len() {
            return None;
        }
        if chunk == id {
            return Some(&data[at + 8..end]);
        }
        at = end;
    }
    None
}

fn parse_groups(body: &[u8]) -> Vec<Group> {
    let word = |at: usize| u32::from_le_bytes([body[at], body[at + 1], body[at + 2], body[at + 3]]);
    let mut groups = Vec::new();
    let mut at = 0usize;
    while at + 52 <= body.len() {
        let name_bytes = &body[at + 8..at + 40];
        let end = name_bytes.iter().position(|&b| b == 0).unwrap_or(32);
        let name = String::from_utf8_lossy(&name_bytes[..end]).into_owned();
        let count = word(at + 48) as usize;
        let list = at + 52;
        let Some(list_end) = count
            .checked_mul(2)
            .and_then(|bytes| list.checked_add(bytes))
        else {
            break;
        };
        if list_end > body.len() {
            break;
        }
        groups.push(Group {
            name,
            hash: word(at + 40),
            word: word(at + 44),
            members: body[list..list_end]
                .chunks_exact(2)
                .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                .collect(),
        });
        at = (list_end + 3) & !3;
    }
    groups
}

impl SceneryGroups {
    /// Both chunks out of `L4RA.BUN`'s bytes. Either missing is an error:
    /// the install ships both, and a runtime without them would silently
    /// treat every breakable prop as a wall.
    pub fn parse(l4ra: &[u8]) -> Result<Self, String> {
        let overrides = top_chunk(l4ra, OVERRIDES_CHUNK)
            .ok_or("L4RA.BUN has no 0x34107 scenery overrides")?
            .chunks_exact(8)
            .map(|entry| {
                let half = |i: usize| u16::from_le_bytes([entry[i], entry[i + 1]]);
                Override {
                    section: half(0),
                    instance: half(2),
                    exclude: half(4),
                    extra: half(6),
                }
            })
            .collect();
        let groups = parse_groups(
            top_chunk(l4ra, GROUPS_CHUNK).ok_or("L4RA.BUN has no 0x34108 scenery groups")?,
        );
        Ok(Self { overrides, groups })
    }

    pub fn group(&self, name: &str) -> Option<&Group> {
        self.groups
            .iter()
            .find(|group| group.name.eq_ignore_ascii_case(name))
    }

    /// A group's members as (section number, instance index).
    pub fn instances(&self, name: &str) -> HashSet<(u16, u16)> {
        self.group(name)
            .map(|group| {
                group
                    .members
                    .iter()
                    .filter_map(|&member| self.overrides.get(member as usize))
                    .map(|entry| (entry.section, entry.instance))
                    .collect()
            })
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(id: u32, body: &[u8]) -> Vec<u8> {
        let mut out = id.to_le_bytes().to_vec();
        out.extend((body.len() as u32).to_le_bytes());
        out.extend(body);
        out
    }

    fn group(name: &str, members: &[u16]) -> Vec<u8> {
        let mut out = vec![0x0B, 0, 0, 0, 0x0B, 0, 0, 0];
        let mut name_bytes = name.as_bytes().to_vec();
        name_bytes.resize(32, 0);
        out.extend(name_bytes);
        out.extend(0x454C_22D2u32.to_le_bytes());
        out.extend(0u32.to_le_bytes());
        out.extend((members.len() as u32).to_le_bytes());
        for member in members {
            out.extend(member.to_le_bytes());
        }
        while out.len() % 4 != 0 {
            out.push(0);
        }
        out
    }

    fn l4ra() -> Vec<u8> {
        let mut overrides = Vec::new();
        for (section, instance) in [(505u16, 36u16), (510, 16), (300, 7)] {
            overrides.extend(section.to_le_bytes());
            overrides.extend(instance.to_le_bytes());
            overrides.extend(0u16.to_le_bytes());
            overrides.extend(1u16.to_le_bytes());
        }
        let mut groups = group("SMOKEABLE", &[0, 2]);
        groups.extend(group("FREE_ROAM", &[1]));
        let mut out = chunk(0x0003_4112, &[0; 12]);
        out.extend(chunk(OVERRIDES_CHUNK, &overrides));
        out.extend(chunk(GROUPS_CHUNK, &groups));
        out
    }

    #[test]
    fn groups_resolve_to_placed_instances() {
        let groups = SceneryGroups::parse(&l4ra()).expect("parse");
        assert_eq!(groups.overrides.len(), 3);
        assert_eq!(groups.groups.len(), 2);
        let smokeable = groups.instances(SMOKEABLE);
        assert_eq!(smokeable.len(), 2);
        assert!(smokeable.contains(&(505, 36)));
        assert!(smokeable.contains(&(300, 7)));
        assert!(
            !smokeable.contains(&(510, 16)),
            "FREE_ROAM is not SMOKEABLE"
        );
    }

    #[test]
    fn an_install_without_the_chunks_is_an_error() {
        assert!(SceneryGroups::parse(&chunk(0x0003_4112, &[0; 12])).is_err());
    }

    /// The shipped groups: `FREE_ROAM` is the 54 instances item 50 counted.
    #[test]
    fn the_shipped_free_roam_group_is_54_instances() {
        let Some(l4ra) = ["../nfsu2/TRACKS/L4RA.BUN"]
            .iter()
            .find_map(|path| std::fs::read(path).ok())
        else {
            return;
        };
        let groups = SceneryGroups::parse(&l4ra).expect("parse");
        assert_eq!(groups.instances(FREE_ROAM).len(), 54);
    }
}
