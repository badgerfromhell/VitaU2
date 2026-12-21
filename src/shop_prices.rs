//! What the shops charge (`0x514280`, `tools/research-run43/BODYSHOP_NOS.md`
//! A.2): each part is a shop item, and the career's price table in
//! `GLOBALB.BUN` (container `0x80034A10`, sub-chunk `0x34A1C`, loaded by
//! `0x512C00` to `0x83845C`) gives an item's price at each of the three
//! levels. Level-4 (unique) parts and items with no price are free. Free roam
//! has no bank, so a price is shown and not charged (ours).

const CAREER_CONTAINER: u32 = 0x8003_4A10;
const PRICES_CHUNK: u32 = 0x0003_4A1C;
/// `[u32 item][3 x 12-byte level]`.
const ROW_BYTES: usize = 40;

/// The shop items `0x501920` gives the body shop's slots.
pub mod item {
    pub const HOOD: u32 = 11;
    pub const SPOILER: u32 = 12;
    pub const RIMS: u32 = 13;
    pub const TAILLIGHT: u32 = 14;
    pub const HEADLIGHT: u32 = 15;
    pub const SKIRT: u32 = 16;
    pub const REAR_BUMPER: u32 = 17;
    pub const FRONT_BUMPER: u32 = 18;
    pub const MIRRORS: u32 = 19;
    pub const ROOF_SCOOP: u32 = 20;
    pub const EXHAUST: u32 = 21;
    pub const WIDEBODY: u32 = 22;
    /// The Carbon Fiber row's (`0x501D70`, item 212): the parts by level, the
    /// kit's and the trunk's conversions at level 3 only.
    pub const CARBON_MIRRORS: u32 = 69;
    pub const CARBON_ROOF_SCOOP: u32 = 70;
    pub const CARBON_SPOILER: u32 = 74;
    pub const CARBON_HOOD: u32 = 75;
    pub const CARBON_KIT: u32 = 85;
    pub const CARBON_TRUNK: u32 = 86;
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    let b = bytes.get(at..at + 4)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// The price table, by item: each level's price, `None` where the table
/// holds -1.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Prices {
    rows: Vec<(u32, [Option<u32>; 3])>,
}

impl Prices {
    /// Out of an uncompressed `GLOBALB.BUN`: the first career container's
    /// table (a second copy further on is the demo's).
    pub fn parse(globalb: &[u8]) -> Option<Self> {
        let mut at = 0usize;
        while at + 8 <= globalb.len() {
            let id = u32_at(globalb, at)?;
            let end = at
                .checked_add(8)?
                .checked_add(u32_at(globalb, at + 4)? as usize)?;
            if end > globalb.len() {
                return None;
            }
            if id == CAREER_CONTAINER {
                let mut inner = at + 8;
                while inner + 8 <= end {
                    let child = u32_at(globalb, inner)?;
                    let size = u32_at(globalb, inner + 4)? as usize;
                    if child == PRICES_CHUNK {
                        let table = globalb.get(inner + 8..inner + 8 + size)?;
                        let rows = table
                            .chunks_exact(ROW_BYTES)
                            .filter_map(|row| {
                                let item = u32_at(row, 0)?;
                                let price = |level: usize| {
                                    let at = 4 + 12 * level + 2;
                                    let value = i16::from_le_bytes([row[at], row[at + 1]]);
                                    (value >= 0).then_some(value as u32)
                                };
                                Some((item, [price(0), price(1), price(2)]))
                            })
                            .collect();
                        return Some(Self { rows });
                    }
                    inner = inner.checked_add(8)?.checked_add(size)?;
                }
                return None;
            }
            at = end;
        }
        None
    }

    /// An item's price at a part's level: nothing for stock (0) and unique
    /// (4) parts, or an item the table does not price.
    pub fn price(&self, item: u32, level: u8) -> u32 {
        match level {
            1..=3 => self
                .rows
                .iter()
                .find(|(each, _)| *each == item)
                .and_then(|(_, prices)| prices[usize::from(level) - 1])
                .unwrap_or(0),
            _ => 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn globalb() -> Option<Vec<u8>> {
        let raw = std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN").ok()?;
        Some(if raw.starts_with(b"JDLZ") {
            gizmo_nfs::compression::decompress(&raw).ok()?
        } else {
            raw
        })
    }

    /// BODYSHOP_NOS.md A.2's table, read back: the front bumper $300, $750
    /// and $1000, the rear $400, $800, $1200, the rims $400 to $1000; stock
    /// and unique free; the wide body priced at no level.
    #[test]
    fn the_body_shops_prices_are_the_careers() {
        let Some(bytes) = globalb() else {
            return;
        };
        let prices = Prices::parse(&bytes).expect("the price table");
        assert_eq!(prices.rows.len(), 86);
        let at = |item, level| prices.price(item, level);
        assert_eq!(
            [1, 2, 3].map(|l| at(item::FRONT_BUMPER, l)),
            [300, 750, 1000]
        );
        assert_eq!(
            [1, 2, 3].map(|l| at(item::REAR_BUMPER, l)),
            [400, 800, 1200]
        );
        assert_eq!([1, 2, 3].map(|l| at(item::RIMS, l)), [400, 800, 1000]);
        assert_eq!([1, 2, 3].map(|l| at(item::TAILLIGHT, l)), [150, 250, 350]);
        assert_eq!(at(item::FRONT_BUMPER, 0), 0);
        assert_eq!(at(item::FRONT_BUMPER, 4), 0);
        assert_eq!([1, 2, 3].map(|l| at(item::WIDEBODY, l)), [0, 0, 0]);
    }
}
