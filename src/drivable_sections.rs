//! The region's visible sections (`0x80034150` in `L4R?.BUN`): where each
//! drivable section lies, and what is drawn from inside it.
//!
//! The loader (`0x5E9C10`) puts each `0x34152` boundary on one of two lists:
//! a section whose letter (`number / 100`, 1 for A) is A to T and whose row
//! (`number % 100`) is 1 to under the offset is a **drivable** section, the
//! rest (the scenery sections, the panoramas `A41`, `A99`, `B41`) go on the
//! other. The offset is `0x34151`'s first word (`0x800DFC`, 20 in Bayview
//! and Region G): drivable section `R9` (1809) is driven over the scenery and
//! collision of section `R29` (1829).
//!
//! **The ground** (item 153): a wheel's query (`0x5E72E0`) searches one
//! collision grid, the one `0x5E68D0` sets from the drivable section holding
//! the point (`0x5DFEB0`, `0x5DB850`: the first boundary on the drivable list
//! whose box and polygon hold it, else the nearest within 0.1 m), whose own
//! section is the drivable one's plus the offset. A neighbour's polygons
//! never compete.
//!
//! **What is drawn** (item 90): `0x34153` lists, for each drivable section,
//! the sections the original draws from inside it.

/// `0x784358`: how far outside every boundary the nearest one is still
/// taken.
pub const EDGE: f32 = 0.1;

/// `0x800DFC` before a region's `0x34151` sets it.
pub const DEFAULT_OFFSET: u16 = 10;

/// How many numbers a group's request holds (N5's `group_union`).
pub const REQUEST_CAPACITY: usize = 384;

/// One drivable section's boundary (`0x34152`).
#[derive(Clone, Debug, PartialEq)]
pub struct Boundary {
    pub section: u16,
    pub min: [f32; 2],
    pub max: [f32; 2],
    pub points: Vec<[f32; 2]>,
}

impl Boundary {
    /// Whether the polygon holds `point` (even-odd, as `0x5D6DD0` counts).
    pub fn contains(&self, point: [f32; 2]) -> bool {
        if point[0] < self.min[0]
            || point[0] > self.max[0]
            || point[1] < self.min[1]
            || point[1] > self.max[1]
        {
            return false;
        }
        let mut inside = false;
        let mut j = self.points.len().wrapping_sub(1);
        for i in 0..self.points.len() {
            let (a, b) = (self.points[i], self.points[j]);
            if (a[1] > point[1]) != (b[1] > point[1])
                && point[0] < (b[0] - a[0]) * (point[1] - a[1]) / (b[1] - a[1]) + a[0]
            {
                inside = !inside;
            }
            j = i;
        }
        inside
    }

    /// The distance from `point` to the polygon's edge.
    pub fn distance(&self, point: [f32; 2]) -> f32 {
        let mut best = f32::MAX;
        let mut j = self.points.len().wrapping_sub(1);
        for i in 0..self.points.len() {
            let (a, b) = (self.points[j], self.points[i]);
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let length = dx * dx + dy * dy;
            let t = if length > 0.0 {
                (((point[0] - a[0]) * dx + (point[1] - a[1]) * dy) / length).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let (x, y) = (a[0] + t * dx - point[0], a[1] + t * dy - point[1]);
            best = best.min((x * x + y * y).sqrt());
            j = i;
        }
        best
    }
}

/// A group of drivable sections that are requested together (`0x34155`,
/// 76 bytes: the members' count at `+24` and the members from `+26`, the
/// extras' count at `+58` and the extras from `+60`). Region F has two, A's
/// four drivable sections and C's.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Group {
    pub members: Vec<u16>,
    pub extras: Vec<u16>,
}

/// A region's drivable sections and what each draws.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DrivableSections {
    /// `0x800DFC`: a drivable section's scenery and collision section is it
    /// plus this.
    pub offset: u16,
    pub drivable: Vec<Boundary>,
    /// Each drivable section and the sections drawn from inside it.
    pub visible: Vec<(u16, Vec<u16>)>,
    /// The groups whose members the streamer requests together
    /// ([`Self::requested`]).
    pub groups: Vec<Group>,
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn f32_at(bytes: &[u8], at: usize) -> Option<f32> {
    Some(f32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

/// Whether `0x5E9C10` puts the section on the drivable list.
pub fn is_drivable(section: u16, offset: u16) -> bool {
    let letter = section / 100;
    let row = section % 100;
    (1..=20).contains(&letter) && row >= 1 && row < offset
}

/// Whether the section is a far row (item 90, N5): a letter's row from
/// twice the offset, past its collision rows (`M42`'s towers, `C77`, the
/// panoramas `A99` and `E95`). The streamer integrates its read at once
/// (`0x5DAB40` leaves only the rows from the offset to under twice it to
/// wait), ranks it 999 under pressure (`0x5D5EB0`) and draws it wherever
/// the camera's list names it (`0x5E96B0`): no distance decides.
pub fn is_far_row(section: u16, offset: u16) -> bool {
    let letter = section / 100;
    let row = section % 100;
    (1..=20).contains(&letter) && row >= 2 * offset
}

impl DrivableSections {
    /// The region bundle's `0x80034150`, or `None` without one.
    pub fn parse(bundle: &[u8]) -> Option<Self> {
        let mut at = 0usize;
        let (start, end) = loop {
            let id = u32_at(bundle, at)?;
            let size = u32_at(bundle, at + 4)? as usize;
            if id == 0x8003_4150 {
                break (at + 8, (at + 8 + size).min(bundle.len()));
            }
            at += 8 + size;
        };
        let mut out = DrivableSections {
            offset: DEFAULT_OFFSET,
            ..Self::default()
        };
        // The offset first: the lists are sorted by it.
        let mut boundaries = Vec::new();
        let mut at = start;
        while at + 8 <= end {
            let id = u32_at(bundle, at)?;
            let size = u32_at(bundle, at + 4)? as usize;
            let body = bundle.get(at + 8..(at + 8 + size).min(end))?;
            match id {
                0x0003_4151 => {
                    out.offset = u32_at(body, 0).map_or(DEFAULT_OFFSET, |value| value as u16);
                }
                0x0003_4152 => {
                    // A list node, the section, the point count, the box, the
                    // centre and the points.
                    let mut q = 0;
                    while q + 36 <= body.len() {
                        let section = u16_at(body, q + 8)?;
                        let count = usize::from(u16_at(body, q + 10)?);
                        let min = [f32_at(body, q + 12)?, f32_at(body, q + 16)?];
                        let max = [f32_at(body, q + 20)?, f32_at(body, q + 24)?];
                        let points = (0..count)
                            .map(|i| {
                                Some([f32_at(body, q + 36 + 8 * i)?, f32_at(body, q + 40 + 8 * i)?])
                            })
                            .collect::<Option<Vec<_>>>()?;
                        boundaries.push(Boundary {
                            section,
                            min,
                            max,
                            points,
                        });
                        q += 36 + 8 * count;
                    }
                }
                0x0003_4153 => {
                    // 164 bytes each: a list node, the section, a count at +16
                    // and the sections from +20.
                    let mut q = 0;
                    while q + 164 <= body.len() {
                        let section = u16_at(body, q + 8)?;
                        let count = (u32_at(body, q + 16)? as usize).min(72);
                        let seen = (0..count)
                            .map(|i| u16_at(body, q + 20 + 2 * i))
                            .collect::<Option<Vec<_>>>()?;
                        out.visible.push((section, seen));
                        q += 164;
                    }
                }
                0x0003_4155 => {
                    let mut q = 0;
                    while q + 76 <= body.len() {
                        let list = |count_at: usize, first: usize, most: usize| {
                            let count = usize::from(u16_at(body, q + count_at)?).min(most);
                            (0..count)
                                .map(|i| u16_at(body, q + first + 2 * i))
                                .collect::<Option<Vec<_>>>()
                        };
                        out.groups.push(Group {
                            members: list(24, 26, 16)?,
                            extras: list(58, 60, 8)?,
                        });
                        q += 76;
                    }
                }
                _ => {}
            }
            at += 8 + size;
        }
        out.drivable = boundaries
            .into_iter()
            .filter(|boundary| is_drivable(boundary.section, out.offset))
            .collect();
        Some(out)
    }

    /// The drivable section holding `point` (`0x5DB850`): the first boundary
    /// that does, else the nearest within [`EDGE`], the lower section on a
    /// tie (`0x5DB770`).
    pub fn at(&self, point: [f32; 2]) -> Option<u16> {
        if let Some(found) = self
            .drivable
            .iter()
            .find(|boundary| boundary.contains(point))
        {
            return Some(found.section);
        }
        self.drivable
            .iter()
            .map(|boundary| (boundary.distance(point), boundary.section))
            .filter(|(distance, _)| *distance < EDGE)
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
            .map(|(_, section)| section)
    }

    /// [`Self::at`], trying the boundary found last first, as the original
    /// keeps the one it found at the front of its list (`0x5DB850`). `hint`
    /// is an index into [`Self::drivable`], updated.
    pub fn at_from(&self, hint: &mut Option<usize>, point: [f32; 2]) -> Option<u16> {
        if let Some(boundary) = hint.and_then(|index| self.drivable.get(index)) {
            if boundary.contains(point) {
                return Some(boundary.section);
            }
        }
        let section = self.at(point)?;
        *hint = self
            .drivable
            .iter()
            .position(|boundary| boundary.section == section);
        Some(section)
    }

    /// The section whose collision and scenery a drivable section is
    /// driven over.
    pub fn collision_section(&self, drivable: u16) -> u16 {
        drivable + self.offset
    }

    /// The sections drawn from inside a drivable section.
    pub fn visible_from(&self, drivable: u16) -> Option<&[u16]> {
        self.visible
            .iter()
            .find(|(section, _)| *section == drivable)
            .map(|(_, seen)| seen.as_slice())
    }

    /// The numbers the streamer requests with the camera in `camera`
    /// (`0x5E5110`, N5): the lists of every member of the group the section
    /// belongs to, in the members' order, then each extra and its collision
    /// section; or, in no group, the section's own list. What is *drawn*
    /// is the section's own list alone ([`Self::visible_from`]): Region F's
    /// A group asks for `B98` from section 103, whose list does not draw it.
    pub fn requested(&self, camera: u16) -> Vec<u16> {
        let Some(group) = self
            .groups
            .iter()
            .find(|group| group.members.contains(&camera))
        else {
            return self.visible_from(camera).unwrap_or_default().to_vec();
        };
        let mut out = Vec::<u16>::new();
        let mut add = |section: u16| {
            if !out.contains(&section) && out.len() < REQUEST_CAPACITY {
                out.push(section);
            }
        };
        for &member in &group.members {
            for &section in self.visible_from(member).unwrap_or_default() {
                add(section);
            }
        }
        for &extra in &group.extras {
            add(extra);
            if is_drivable(extra, self.offset) {
                add(extra + self.offset);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const L4RA: &str = "../nfsu2/TRACKS/L4RA.BUN";
    const L4RG: &str = "../nfsu2/TRACKS/L4RG.BUN";

    /// `0x5E9C10`'s split: rows 1 to under the offset of letters A to T.
    #[test]
    fn the_loader_splits_the_drivable_sections_off() {
        assert!(is_drivable(1809, 20));
        assert!(is_drivable(101, 20));
        assert!(!is_drivable(1829, 20));
        assert!(!is_drivable(199, 20));
        assert!(!is_drivable(141, 20));
        assert!(!is_drivable(2401, 20));
        assert!(!is_drivable(100, 20));
    }

    /// `0x5D5EB0`'s 999 rows: a letter's rows from twice the offset; the
    /// collision rows below it, the drivable rows and the X, Y and Z banks
    /// are none.
    #[test]
    fn the_far_rows_start_at_twice_the_offset() {
        for far in [1341, 1342, 1350, 341, 397, 199, 595, 2099] {
            assert!(is_far_row(far, 20), "{far}");
        }
        for near in [1339, 1321, 1309, 121, 2401, 2499, 2501, 2600, 100] {
            assert!(!is_far_row(near, 20), "{near}");
        }
        assert!(is_far_row(120, 10));
    }

    /// Region G: the test tracks' area is drivable section 101, whose
    /// collision is A21's (121), and from which the original draws A21 and
    /// `PAN_Skyline` (A99) but never `TRN_PANARAMAB_01` (241).
    #[test]
    fn the_test_tracks_lie_in_section_101() {
        let Ok(bundle) = std::fs::read(L4RG) else {
            return;
        };
        let sections = DrivableSections::parse(&bundle).expect("visible sections");
        assert_eq!(sections.offset, 20);
        for pole in [[-1745.2, -1946.8], [-1646.6, -1983.0], [-1923.6, -2108.3]] {
            assert_eq!(sections.at(pole), Some(101), "{pole:?}");
        }
        assert_eq!(sections.collision_section(101), 121);
        let seen = sections.visible_from(101).expect("101's list");
        assert_eq!(seen, &[101, 121, 199, 2401, 2501]);
        assert!(sections
            .visible
            .iter()
            .all(|(_, seen)| !seen.contains(&241)));
    }

    /// Bayview, run 0104's marks 4 and 3: the road at (-300, 258.6) is
    /// driven over R29's collision (record 275), and (-702, 250) over F39's
    /// (record 114); the floors of records 118 and 122 under them are
    /// another section's.
    #[test]
    fn a_stacked_road_takes_its_own_sections_collision() {
        let Ok(bundle) = std::fs::read(L4RA) else {
            return;
        };
        let sections = DrivableSections::parse(&bundle).expect("visible sections");
        assert_eq!(sections.offset, 20);
        let mark_4 = sections.at([-300.0, 258.6]).expect("mark 4");
        assert_eq!(sections.collision_section(mark_4), 1829);
        let mark_3 = sections.at([-702.0, 250.0]).expect("mark 3");
        assert_eq!(sections.collision_section(mark_3), 639);
    }
}
