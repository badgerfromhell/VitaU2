use crate::track_streamer::{TrackStreamer, TrackStreamerRecord};

use crate::world_topology::{self, TopologyHeader};

#[cfg(test)]
use std::fs::File;

#[cfg(test)]
use std::io::{Read, Seek, SeekFrom};

#[derive(Clone, Copy, Debug)]
struct Rect {
    min_x: f32,
    min_y: f32,
    max_x: f32,
    max_y: f32,
}

impl Rect {
    fn expanded(self, margin: f32) -> Self {
        let margin = margin.max(0.0);

        Self {
            min_x: self.min_x - margin,
            min_y: self.min_y - margin,
            max_x: self.max_x + margin,
            max_y: self.max_y + margin,
        }
    }

    fn center(self) -> [f32; 2] {
        [
            (self.min_x + self.max_x) * 0.5,
            (self.min_y + self.max_y) * 0.5,
        ]
    }

    fn contains(self, position: [f32; 2]) -> bool {
        position[0] >= self.min_x
            && position[0] <= self.max_x
            && position[1] >= self.min_y
            && position[1] <= self.max_y
    }

    fn center_distance_squared(self, position: [f32; 2]) -> f32 {
        let center = self.center();

        let dx = position[0] - center[0];

        let dy = position[1] - center[1];

        dx * dx + dy * dy
    }
}

#[derive(Clone, Copy, Debug)]
pub struct VitaSectionBounds {
    pub record_index: usize,
    pub section_number: u32,
    rect: Rect,
    /// Where the record is wanted from: its collision rectangle unless
    /// [`VitaResidencyIndex::set_footprint`] gave it another (Region F's
    /// scenery-only records, which have no collision rectangle).
    footprint: Rect,
}

impl VitaSectionBounds {
    pub fn center(self) -> [f32; 2] {
        self.rect.center()
    }

    /// The collision topology's rectangle (`0x34131`): the record under a
    /// point, the supplements it owns and the neighbours it resolves from.
    pub fn bounds(self) -> ([f32; 2], [f32; 2]) {
        (
            [self.rect.min_x, self.rect.min_y],
            [self.rect.max_x, self.rect.max_y],
        )
    }

    /// Where the record's residency is decided from: the residency policy
    /// and the start's neighbourhood read this, not [`Self::bounds`].
    pub fn footprint(self) -> ([f32; 2], [f32; 2]) {
        (
            [self.footprint.min_x, self.footprint.min_y],
            [self.footprint.max_x, self.footprint.max_y],
        )
    }
}

#[derive(Clone, Debug, Default)]
pub struct VitaResidencyIndex {
    sections: Vec<VitaSectionBounds>,
    /// The scenes each section's record installs, in step with `sections`
    /// (`world_topology::scenery_scenes`).
    scenes: Vec<Vec<i32>>,
}

fn tight_rect(header: &TopologyHeader) -> Rect {
    Rect {
        min_x: header.bounds_min[0],
        min_y: header.bounds_min[1],
        max_x: header.bounds_max[0],
        max_y: header.bounds_max[1],
    }
}

fn intersects(a: Rect, b: Rect) -> bool {
    a.max_x >= b.min_x && b.max_x >= a.min_x && a.max_y >= b.min_y && b.max_y >= a.min_y
}

#[cfg(test)]
fn read_record(file: &mut File, record: &TrackStreamerRecord) -> Result<Vec<u8>, String> {
    file.seek(SeekFrom::Start(record.stream_offset as u64))
        .map_err(|e| {
            format!(
                "seek rec {} @ 0x{:08X}: {}",
                record.index, record.stream_offset, e
            )
        })?;

    let mut bytes = vec![0u8; record.stream_span as usize];

    file.read_exact(&mut bytes).map_err(|e| {
        format!(
            "read rec {} span 0x{:08X}: {}",
            record.index, record.stream_span, e
        )
    })?;

    Ok(bytes)
}

/// A little-endian writer, for the indices' file (`index_cache`).
#[derive(Default)]
pub struct Writer(pub Vec<u8>);

impl Writer {
    pub fn bytes(&mut self, bytes: &[u8]) {
        self.0.extend_from_slice(bytes);
    }
    pub fn u8(&mut self, value: u8) {
        self.0.push(value);
    }
    pub fn u16(&mut self, value: u16) {
        self.bytes(&value.to_le_bytes());
    }
    pub fn u32(&mut self, value: u32) {
        self.bytes(&value.to_le_bytes());
    }
    pub fn i32(&mut self, value: i32) {
        self.bytes(&value.to_le_bytes());
    }
    /// A float by its bits, so it reads back exactly.
    pub fn f32(&mut self, value: f32) {
        self.u32(value.to_bits());
    }
    pub fn len(&mut self, len: usize) {
        self.u32(len as u32);
    }
    pub fn text(&mut self, text: &str) {
        self.len(text.len());
        self.bytes(text.as_bytes());
    }
}

/// A little-endian reader over the indices' file's body.
pub struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, at: 0 }
    }
    /// Whether every byte has been read.
    pub fn is_done(&self) -> bool {
        self.at == self.bytes.len()
    }
    pub fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let end = self.at.checked_add(n)?;
        let taken = self.bytes.get(self.at..end)?;
        self.at = end;
        Some(taken)
    }
    pub fn u8(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }
    pub fn u16(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes(self.take(2)?.try_into().ok()?))
    }
    pub fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    pub fn i32(&mut self) -> Option<i32> {
        Some(i32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    pub fn f32(&mut self) -> Option<f32> {
        Some(f32::from_bits(self.u32()?))
    }
    /// A count, held to what the rest of the body could hold at `each`
    /// bytes an entry, so a damaged count cannot ask for a huge vector.
    pub fn len(&mut self, each: usize) -> Option<usize> {
        let len = self.u32()? as usize;
        (len.checked_mul(each.max(1))? <= self.bytes.len() - self.at).then_some(len)
    }
    pub fn text(&mut self) -> Option<String> {
        let len = self.len(1)?;
        String::from_utf8(self.take(len)?.to_vec()).ok()
    }
}

/// The directory indices of Bayview's 255 primary world sections, established
/// by the phase-1 census (`track_region::BAYVIEW`; Region G's are 6 to 31).
pub const FIRST_PRIMARY_RECORD: usize = 26;
pub const LAST_PRIMARY_RECORD: usize = 280;

impl VitaResidencyIndex {
    /// Bayview's index.
    pub fn build(directory: &TrackStreamer, stream_path: &str) -> Result<Self, String> {
        Self::build_range(
            directory,
            stream_path,
            FIRST_PRIMARY_RECORD..=LAST_PRIMARY_RECORD,
        )
    }

    /// A region's index over its primary records (`track_region::Region`),
    /// out of each record's topology and scenery containers alone
    /// (`vita_stream::INDEX_CHUNKS`, REPORT-cpu 2.4): the whole records were
    /// most of the boot's reading.
    pub fn build_range(
        directory: &TrackStreamer,
        stream_path: &str,
        primary: std::ops::RangeInclusive<usize>,
    ) -> Result<Self, String> {
        let mut reader = crate::vita_stream::ChunkReader::open(stream_path)?;
        Self::build_range_from(directory, primary, |record| {
            reader.chunks(record, &crate::vita_stream::INDEX_CHUNKS)
        })
    }

    /// [`Self::build_range`] out of the whole records, as it was read until
    /// REPORT-cpu 2.4, to prove the two the same.
    #[cfg(test)]
    pub fn build_range_whole(
        directory: &TrackStreamer,
        stream_path: &str,
        primary: std::ops::RangeInclusive<usize>,
    ) -> Result<Self, String> {
        let mut file =
            File::open(stream_path).map_err(|e| format!("open {}: {}", stream_path, e))?;
        Self::build_range_from(directory, primary, |record| read_record(&mut file, record))
    }

    /// [`Self::build_range`] over the records as `read` gives them.
    fn build_range_from(
        directory: &TrackStreamer,
        primary: std::ops::RangeInclusive<usize>,
        mut read: impl FnMut(&TrackStreamerRecord) -> Result<Vec<u8>, String>,
    ) -> Result<Self, String> {
        let mut sections = Vec::<VitaSectionBounds>::with_capacity(primary.clone().count());
        let mut scenes = Vec::<Vec<i32>>::with_capacity(primary.clone().count());

        for record_index in primary {
            let record = directory
                .record(record_index)
                .ok_or_else(|| format!("primary record {} missing", record_index))?;

            let bytes = read(record)?;

            let header = world_topology::parse_topology_header(&bytes)?;

            if header.section_number != record.section_number {
                return Err(format!(
                    "record {} section mismatch: directory {} topology {}",
                    record_index, record.section_number, header.section_number,
                ));
            }

            let rect = tight_rect(&header);
            sections.push(VitaSectionBounds {
                record_index,
                section_number: record.section_number,
                rect,
                footprint: rect,
            });
            scenes.push(world_topology::scenery_scenes(&bytes));
        }

        Ok(Self { sections, scenes })
    }

    /// The index into its file (`index_cache`): each section's record,
    /// number and rectangle, and its scenes. A footprint moved by
    /// [`Self::set_footprint`] is not kept; the file is written as built.
    pub fn write_to(&self, out: &mut Writer) {
        out.len(self.sections.len());
        for (section, scenes) in self.sections.iter().zip(&self.scenes) {
            out.len(section.record_index);
            out.u32(section.section_number);
            for value in [
                section.rect.min_x,
                section.rect.min_y,
                section.rect.max_x,
                section.rect.max_y,
            ] {
                out.f32(value);
            }
            out.len(scenes.len());
            for &scene in scenes {
                out.i32(scene);
            }
        }
    }

    /// [`Self::write_to`]'s index back, each footprint its rectangle.
    pub fn read_from(r: &mut Reader) -> Option<Self> {
        let count = r.len(28)?;
        let mut sections = Vec::with_capacity(count);
        let mut scenes = Vec::with_capacity(count);
        for _ in 0..count {
            let record_index = r.u32()? as usize;
            let section_number = r.u32()?;
            let rect = Rect {
                min_x: r.f32()?,
                min_y: r.f32()?,
                max_x: r.f32()?,
                max_y: r.f32()?,
            };
            sections.push(VitaSectionBounds {
                record_index,
                section_number,
                rect,
                footprint: rect,
            });
            let n = r.len(4)?;
            scenes.push((0..n).map(|_| r.i32()).collect::<Option<Vec<_>>>()?);
        }
        // `scenes` and `section` find a record by its distance from the
        // first, so the records run one after another.
        let consecutive = sections
            .windows(2)
            .all(|pair| pair[1].record_index == pair[0].record_index + 1);
        consecutive.then_some(Self { sections, scenes })
    }

    /// The scenes the record installs (`world_topology::scenery_scenes`);
    /// none for a record the index does not hold.
    pub fn scenes(&self, record_index: usize) -> &[i32] {
        self.section(record_index)
            .and_then(|section| {
                let at = section.record_index - self.sections.first()?.record_index;
                self.scenes.get(at)
            })
            .map_or(&[], Vec::as_slice)
    }

    /// Wants the record from `min`..`max` rather than from its collision
    /// rectangle (`region_scenes`). False when the index does not hold it.
    pub fn set_footprint(&mut self, record_index: usize, min: [f32; 2], max: [f32; 2]) -> bool {
        let Some(first) = self.sections.first().map(|section| section.record_index) else {
            return false;
        };
        let Some(section) = record_index
            .checked_sub(first)
            .and_then(|at| self.sections.get_mut(at))
            .filter(|section| section.record_index == record_index)
        else {
            return false;
        };
        section.footprint = Rect {
            min_x: min[0],
            min_y: min[1],
            max_x: max[0],
            max_y: max[1],
        };
        true
    }

    /// [`Self::overlap_record_indices_with_margin`] over the footprints,
    /// which are the collision rectangles wherever none was set.
    pub fn overlap_footprints_with_margin(
        &self,
        target_index: usize,
        margin: f32,
    ) -> Result<Vec<usize>, String> {
        let target = self.section(target_index).ok_or_else(|| {
            format!(
                "target record {} missing from residency index",
                target_index
            )
        })?;

        let target_rect = target.footprint.expanded(margin);

        Ok(self
            .sections
            .iter()
            .filter(|candidate| {
                candidate.record_index == target_index
                    || intersects(target_rect, candidate.footprint)
            })
            .map(|candidate| candidate.record_index)
            .collect())
    }

    pub fn len(&self) -> usize {
        self.sections.len()
    }

    /// The records it holds, in order.
    pub fn records(&self) -> impl Iterator<Item = usize> + '_ {
        self.sections.iter().map(|section| section.record_index)
    }

    pub fn section(&self, record_index: usize) -> Option<&VitaSectionBounds> {
        record_index
            .checked_sub(self.sections.first()?.record_index)
            .and_then(|index| self.sections.get(index))
            .filter(|section| section.record_index == record_index)
    }

    pub fn record_center(&self, record_index: usize) -> Option<[f32; 2]> {
        self.section(record_index).map(|section| section.center())
    }

    pub fn record_contains_position(&self, record_index: usize, position: [f32; 2]) -> bool {
        self.section(record_index)
            .map(|section| section.rect.contains(position))
            .unwrap_or(false)
    }

    pub fn target_record_at_position(&self, position: [f32; 2]) -> Option<usize> {
        // Prefer containing sections. Overlapping bounds
        // are resolved by the nearest section center.
        let containing = self
            .sections
            .iter()
            .filter(|section| section.rect.contains(position))
            .min_by(|a, b| {
                a.rect
                    .center_distance_squared(position)
                    .total_cmp(&b.rect.center_distance_squared(position))
            });

        containing.map(|section| section.record_index)
    }

    /// The record whose collision rectangle stands nearest the box, the
    /// lowest-indexed on a tie, and the square of the metres between them: 0
    /// for one it touches (`world_semantics::bounds_intersect`).
    pub fn nearest_record(&self, bounds: ([f32; 2], [f32; 2])) -> Option<(usize, f32)> {
        self.sections
            .iter()
            .map(|section| {
                let rect = section.rect;
                let dx = (rect.min_x - bounds.1[0])
                    .max(bounds.0[0] - rect.max_x)
                    .max(0.0);
                let dy = (rect.min_y - bounds.1[1])
                    .max(bounds.0[1] - rect.max_y)
                    .max(0.0);
                (section.record_index, dx * dx + dy * dy)
            })
            .min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)))
    }

    /// Every record whose rectangle holds one of `points`, once each: those
    /// holding the first point first, nearest centre first, then the
    /// others' in the points' order. Sections overlap, and the one nearest
    /// its centre ([`Self::target_record_at_position`]) need not hold the
    /// ground under the point (run 0338: the drift at -1126 -591 is in E24,
    /// E26 and E27, its ground E24's and the nearest centre E27's).
    pub fn records_holding(&self, points: &[[f32; 2]]) -> Vec<usize> {
        let mut out = Vec::new();
        for &point in points {
            let mut here: Vec<&VitaSectionBounds> = self
                .sections
                .iter()
                .filter(|section| section.rect.contains(point))
                .collect();
            here.sort_by(|a, b| {
                a.rect
                    .center_distance_squared(point)
                    .total_cmp(&b.rect.center_distance_squared(point))
            });
            for section in here {
                if !out.contains(&section.record_index) {
                    out.push(section.record_index);
                }
            }
        }
        out
    }

    /// Walk the projected travel line and return the first section entered
    /// after leaving the current section. Sampling the first boundary avoids
    /// requesting a farther section while the immediately adjacent one is
    /// still the region the car is about to need.
    pub fn first_target_along_ray(
        &self,
        current_record: usize,
        position: [f32; 2],
        direction: [f32; 2],
        distance: f32,
        step: f32,
    ) -> Option<(usize, f32)> {
        let length = direction[0].hypot(direction[1]);
        if length <= 0.000_1 || distance <= 0.0 {
            return None;
        }
        let direction = [direction[0] / length, direction[1] / length];
        let step = step.clamp(2.0, distance.max(2.0));
        let mut travelled = step;
        while travelled <= distance + 0.001 {
            let sample = [
                position[0] + direction[0] * travelled,
                position[1] + direction[1] * travelled,
            ];
            if !self.record_contains_position(current_record, sample) {
                if let Some(target) = self.target_record_at_position(sample) {
                    if target != current_record {
                        return Some((target, travelled));
                    }
                }
            }
            travelled += step;
        }
        None
    }

    /// Return the first section on the projected path which is not already in
    /// the active neighbourhood. Region bounds overlap heavily, so rebuilding
    /// as soon as the ray leaves only the neighbourhood's centre record causes
    /// churn between neighbours that are already resident. Looking for the
    /// first genuinely absent section turns the active overlap into useful
    /// preparation distance and reports how much path remains before it is
    /// reached.
    pub fn first_nonresident_target_along_ray(
        &self,
        resident_records: &[usize],
        position: [f32; 2],
        direction: [f32; 2],
        distance: f32,
        step: f32,
    ) -> Option<(usize, f32)> {
        let length = direction[0].hypot(direction[1]);
        if length <= 0.000_1 || distance <= 0.0 {
            return None;
        }
        let direction = [direction[0] / length, direction[1] / length];
        let step = step.clamp(2.0, distance.max(2.0));
        let mut travelled = step;
        while travelled <= distance + 0.001 {
            let sample = [
                position[0] + direction[0] * travelled,
                position[1] + direction[1] * travelled,
            ];
            if let Some(target) = self.target_record_at_position(sample) {
                if !resident_records.contains(&target) {
                    return Some((target, travelled));
                }
            }
            travelled += step;
        }
        None
    }

    pub fn tight_overlap_record_indices(&self, target_index: usize) -> Result<Vec<usize>, String> {
        self.overlap_record_indices_with_margin(target_index, 0.0)
    }

    pub fn overlap_record_indices_with_margin(
        &self,
        target_index: usize,
        margin: f32,
    ) -> Result<Vec<usize>, String> {
        let target = self.section(target_index).ok_or_else(|| {
            format!(
                "target record {} missing from residency index",
                target_index
            )
        })?;

        let target_rect = target.rect.expanded(margin);

        Ok(self
            .sections
            .iter()
            .filter(|candidate| {
                candidate.record_index == target_index || intersects(target_rect, candidate.rect)
            })
            .map(|candidate| candidate.record_index)
            .collect())
    }
}

pub fn tight_overlap_record_indices(
    directory: &TrackStreamer,
    stream_path: &str,
    target_index: usize,
) -> Result<Vec<usize>, String> {
    VitaResidencyIndex::build(directory, stream_path)?.tight_overlap_record_indices(target_index)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn section(record_index: usize, min_x: f32, max_x: f32) -> VitaSectionBounds {
        let rect = Rect {
            min_x,
            min_y: 0.0,
            max_x,
            max_y: 10.0,
        };
        VitaSectionBounds {
            record_index,
            section_number: record_index as u32,
            rect,
            footprint: rect,
        }
    }

    fn index_of(sections: Vec<VitaSectionBounds>) -> VitaResidencyIndex {
        VitaResidencyIndex {
            scenes: vec![Vec::new(); sections.len()],
            sections,
        }
    }

    /// The nearest record to a box: one it touches before any other, the
    /// lowest-indexed on a tie, and the square of the metres between.
    #[test]
    fn the_nearest_record_is_by_the_gap_between_the_boxes() {
        let index = index_of(vec![
            section(26, 0.0, 10.0),
            section(27, 15.0, 25.0),
            section(28, 25.0, 40.0),
        ]);
        let nearest = |x: [f32; 2], y: [f32; 2]| index.nearest_record(([x[0], y[0]], [x[1], y[1]]));
        // Touching both 27 and 28.
        assert_eq!(nearest([25.0, 25.0], [2.0, 3.0]), Some((27, 0.0)));
        assert_eq!(nearest([24.0, 60.0], [2.0, 3.0]), Some((27, 0.0)));
        // 3 m past 28 and 4 m over it.
        assert_eq!(nearest([43.0, 44.0], [14.0, 15.0]), Some((28, 25.0)));
        // Between 26 and 27, nearer 26, then midway.
        assert_eq!(nearest([11.0, 12.0], [0.0, 1.0]), Some((26, 1.0)));
        assert_eq!(nearest([12.0, 13.0], [0.0, 1.0]), Some((26, 4.0)));
        assert_eq!(
            index_of(Vec::new()).nearest_record(([0.0; 2], [1.0; 2])),
            None
        );
    }

    #[test]
    fn margin_bridges_small_topology_gaps() {
        let index = index_of(vec![section(26, 0.0, 10.0), section(27, 15.0, 25.0)]);

        assert_eq!(index.tight_overlap_record_indices(26).unwrap(), vec![26],);

        assert_eq!(
            index.overlap_record_indices_with_margin(26, 5.0,).unwrap(),
            vec![26, 27],
        );
        // With no footprint set the two readings are one.
        for margin in [0.0, 5.0, 64.0] {
            assert_eq!(
                index.overlap_footprints_with_margin(26, margin).unwrap(),
                index
                    .overlap_record_indices_with_margin(26, margin)
                    .unwrap(),
            );
        }
    }

    /// A record with a footprint is wanted from there: its collision
    /// rectangle (and so the record under a point, the supplements it owns)
    /// is the topology's still.
    #[test]
    fn a_footprint_moves_the_wanting_and_not_the_collision() {
        let mut index = index_of(vec![section(5, 0.0, 10.0), section(6, 100.0, 110.0)]);
        assert_eq!(index.overlap_footprints_with_margin(5, 0.0).unwrap(), [5]);
        assert!(index.set_footprint(6, [-200.0, -5.0], [20.0, 20.0]));
        assert!(!index.set_footprint(7, [0.0, 0.0], [1.0, 1.0]));
        assert_eq!(
            index.overlap_footprints_with_margin(5, 0.0).unwrap(),
            [5, 6]
        );
        assert_eq!(
            index.overlap_record_indices_with_margin(5, 0.0).unwrap(),
            [5]
        );
        assert_eq!(index.section(6).unwrap().bounds().0, [100.0, 0.0]);
        assert_eq!(index.section(6).unwrap().footprint().0, [-200.0, -5.0]);
        assert_eq!(index.target_record_at_position([105.0, 5.0]), Some(6));
        assert_eq!(index.target_record_at_position([5.0, 5.0]), Some(5));
        assert!(index.scenes(5).is_empty());
    }

    /// Every section holding a point, the point's own nearest centre
    /// first, and the wheels' beyond it.
    #[test]
    fn the_records_holding_points_are_every_overlapping_one() {
        // 7 spans 0..30, 8 spans 12..24 and 9 spans 18..40: x 19 is in
        // all three, 8's centre nearest, then 7's, then 9's.
        let index = index_of(vec![
            section(7, 0.0, 30.0),
            section(8, 12.0, 24.0),
            section(9, 18.0, 40.0),
        ]);
        assert_eq!(index.target_record_at_position([19.0, 5.0]), Some(8));
        assert_eq!(index.records_holding(&[[19.0, 5.0]]), vec![8, 7, 9]);
        // The first point's own first: x 12 is 7's and 8's, 7's centre
        // nearer; a wheel at 35 adds 9.
        assert_eq!(index.records_holding(&[[12.0, 5.0]]), vec![7, 8]);
        assert_eq!(
            index.records_holding(&[[12.0, 5.0], [5.0, 5.0], [35.0, 5.0]]),
            vec![7, 8, 9]
        );
        assert!(index.records_holding(&[[50.0, 5.0]]).is_empty());
    }

    #[test]
    fn ray_prefetch_returns_the_first_section_not_the_far_sample() {
        let index = index_of(vec![
            section(26, 0.0, 10.0),
            section(27, 10.0, 20.0),
            section(28, 20.0, 30.0),
        ]);
        assert_eq!(
            index.first_target_along_ray(26, [5.0, 5.0], [1.0, 0.0], 30.0, 2.0),
            Some((27, 6.0)),
        );
    }

    #[test]
    fn ray_prefetch_skips_the_already_resident_neighbourhood() {
        let index = index_of(vec![
            section(26, 0.0, 10.0),
            section(27, 10.0, 20.0),
            section(28, 20.0, 30.0),
            section(29, 30.0, 40.0),
        ]);
        assert_eq!(
            index.first_nonresident_target_along_ray(
                &[26, 27, 28],
                [5.0, 5.0],
                [1.0, 0.0],
                40.0,
                2.0,
            ),
            Some((29, 26.0)),
        );
    }
}
