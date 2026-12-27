use crate::track_streamer::TrackStreamer;
use crate::vita_stream;
use crate::world;
use crate::world_semantics;
use crate::world_topology;

#[derive(Clone, Debug)]
struct SupplementalSection {
    scenery_index: usize,
    object_bounds: Vec<([f32; 2], [f32; 2])>,
}

#[derive(Clone, Debug)]
struct SupplementalRecord {
    record_index: usize,
    sections: Vec<SupplementalSection>,
}

#[derive(Debug)]
pub struct LoadedSupplement {
    pub record_index: usize,
    pub bytes: Vec<u8>,
    pub scenery_indices: Vec<usize>,
}

/// A record the streamer holds by the car's drivable section rather than a
/// primary record owning its objects (item 90, N5): a panorama (`A99`,
/// `E95`), cooked on its own as the backdrop, or a far row (`M42`'s towers,
/// `C77`), a section past its letter's collision rows whose objects are
/// cooked on their own as world. Held while the car's section asks for it
/// and drawn while the camera's lists it, as the original's streamer holds
/// and draws it (`panorama_hold`); never by a primary record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeldRecord {
    pub record_index: usize,
    /// The directory's name, `A99`.
    pub name: String,
    /// The directory's section number, 199.
    pub section_number: u16,
    /// The scenes its containers install that it draws: what a visible list
    /// names to draw it, and what its batches carry.
    pub scenes: Vec<u16>,
}

/// What a supplement record's containers install: each scene, and whether
/// it places a panorama the backdrop draws or world objects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SceneContent {
    scene: u16,
    panorama: bool,
    local: bool,
}

/// A supplement record's scenes, for the held records.
#[derive(Clone, Debug)]
struct RecordScenes {
    record_index: usize,
    name: String,
    section_number: u16,
    scenes: Vec<SceneContent>,
}

#[derive(Clone, Debug, Default)]
pub struct VitaSupplementIndex {
    records: Vec<SupplementalRecord>,
    panoramas: Vec<HeldRecord>,
    scenes: Vec<RecordScenes>,
}

fn expanded_bounds(bounds: ([f32; 2], [f32; 2]), margin: f32) -> ([f32; 2], [f32; 2]) {
    let margin = margin.max(0.0);
    (
        [bounds.0[0] - margin, bounds.0[1] - margin],
        [bounds.1[0] + margin, bounds.1[1] + margin],
    )
}

fn section_local_object_bounds(section: &world::SectionSummary) -> Vec<([f32; 2], [f32; 2])> {
    section
        .instances
        .iter()
        .filter_map(|instance| {
            let definition = section.scenery_defs.get(instance.info_index as usize)?;
            // Not a panorama, which is cooked on its own (item 90).
            world_semantics::is_local_world_object(&definition.name)
                .then(|| world_semantics::bounds_xy(instance.bounds_min, instance.bounds_max))
                .flatten()
        })
        .collect()
}

/// Whether a container places a panorama the backdrop draws.
fn section_holds_panorama(section: &world::SectionSummary) -> bool {
    section.instances.iter().any(|instance| {
        section
            .scenery_defs
            .get(instance.info_index as usize)
            .is_some_and(|definition| world_semantics::is_drawable_backdrop(&definition.name))
    })
}

impl VitaSupplementIndex {
    /// Out of each record's topology and scenery containers alone, the
    /// stream opened once (`vita_stream::INDEX_CHUNKS`, REPORT-cpu 2.4): it
    /// read every record whole, the primaries too, to skip them.
    pub fn build(directory: &TrackStreamer, stream_path: &str) -> Result<Self, String> {
        Self::build_past(directory, stream_path, 1..=0)
    }

    /// [`Self::build`] with the region's primary records not read: the
    /// residency index has already read each of them as topology
    /// (`VitaResidencyIndex::build_range` refuses one that is not), and a
    /// topology record is skipped here, so the index is the same. Bayview's
    /// walk read 392 records, its 255 primaries again among them (run 0246's
    /// boot, `tools/research-race-load/REPORT.md`).
    pub fn build_past(
        directory: &TrackStreamer,
        stream_path: &str,
        primary: std::ops::RangeInclusive<usize>,
    ) -> Result<Self, String> {
        let mut reader = vita_stream::ChunkReader::open(stream_path)?;
        Self::build_from(directory, primary, |record| {
            reader.chunks(record, &vita_stream::INDEX_CHUNKS)
        })
    }

    /// [`Self::build_past`] over the records as `read` gives them.
    fn build_from(
        directory: &TrackStreamer,
        primary: std::ops::RangeInclusive<usize>,
        mut read: impl FnMut(&crate::track_streamer::TrackStreamerRecord) -> Result<Vec<u8>, String>,
    ) -> Result<Self, String> {
        let mut records = Vec::new();
        let mut panoramas = Vec::new();
        let mut record_scenes = Vec::new();

        for record in directory.payload_records() {
            if primary.contains(&record.index) {
                continue;
            }
            let bytes = read(record)?;
            if world_topology::parse_topology_header(&bytes).is_ok() {
                continue;
            }

            let Ok(scenery_count) = world::scenery_container_count(&bytes) else {
                continue;
            };
            let mut sections = Vec::new();
            let mut scenes = Vec::new();
            let mut contents = Vec::<SceneContent>::new();
            for scenery_index in 0..scenery_count {
                let Ok(section) = world::inspect_section(&bytes, scenery_index) else {
                    continue;
                };
                let panorama = section_holds_panorama(&section);
                if panorama {
                    if let Ok(scene) = u16::try_from(section.section_number) {
                        if !scenes.contains(&scene) {
                            scenes.push(scene);
                        }
                    }
                }
                let object_bounds = section_local_object_bounds(&section);
                if let Ok(scene) = u16::try_from(section.section_number) {
                    let local = !object_bounds.is_empty();
                    match contents.iter_mut().find(|content| content.scene == scene) {
                        Some(content) => {
                            content.panorama |= panorama;
                            content.local |= local;
                        }
                        None => contents.push(SceneContent {
                            scene,
                            panorama,
                            local,
                        }),
                    }
                }
                if !object_bounds.is_empty() {
                    sections.push(SupplementalSection {
                        scenery_index,
                        object_bounds,
                    });
                }
            }

            if !sections.is_empty() {
                records.push(SupplementalRecord {
                    record_index: record.index,
                    sections,
                });
            }
            if !scenes.is_empty() {
                panoramas.push(HeldRecord {
                    record_index: record.index,
                    name: record.name.clone(),
                    section_number: record.section_number as u16,
                    scenes,
                });
            }
            if !contents.is_empty() {
                record_scenes.push(RecordScenes {
                    record_index: record.index,
                    name: record.name.clone(),
                    section_number: record.section_number as u16,
                    scenes: contents,
                });
            }
        }

        Ok(Self {
            records,
            panoramas,
            scenes: record_scenes,
        })
    }

    pub fn len(&self) -> usize {
        self.records.len()
    }

    /// The index into its file (`index_cache`), all three lists as built.
    pub fn write_to(&self, out: &mut crate::vita_residency::Writer) {
        out.len(self.records.len());
        for record in &self.records {
            out.len(record.record_index);
            out.len(record.sections.len());
            for section in &record.sections {
                out.len(section.scenery_index);
                out.len(section.object_bounds.len());
                for (min, max) in &section.object_bounds {
                    for value in [min[0], min[1], max[0], max[1]] {
                        out.f32(value);
                    }
                }
            }
        }
        out.len(self.panoramas.len());
        for held in &self.panoramas {
            out.len(held.record_index);
            out.text(&held.name);
            out.u16(held.section_number);
            out.len(held.scenes.len());
            for &scene in &held.scenes {
                out.u16(scene);
            }
        }
        out.len(self.scenes.len());
        for record in &self.scenes {
            out.len(record.record_index);
            out.text(&record.name);
            out.u16(record.section_number);
            out.len(record.scenes.len());
            for content in &record.scenes {
                out.u16(content.scene);
                out.u8(u8::from(content.panorama) | u8::from(content.local) << 1);
            }
        }
    }

    /// [`Self::write_to`]'s index back.
    pub fn read_from(r: &mut crate::vita_residency::Reader) -> Option<Self> {
        let count = r.len(8)?;
        let mut records = Vec::with_capacity(count);
        for _ in 0..count {
            let record_index = r.u32()? as usize;
            let count = r.len(8)?;
            let mut sections = Vec::with_capacity(count);
            for _ in 0..count {
                let scenery_index = r.u32()? as usize;
                let n = r.len(16)?;
                let object_bounds = (0..n)
                    .map(|_| Some(([r.f32()?, r.f32()?], [r.f32()?, r.f32()?])))
                    .collect::<Option<Vec<_>>>()?;
                sections.push(SupplementalSection {
                    scenery_index,
                    object_bounds,
                });
            }
            records.push(SupplementalRecord {
                record_index,
                sections,
            });
        }
        let count = r.len(12)?;
        let mut panoramas = Vec::with_capacity(count);
        for _ in 0..count {
            let record_index = r.u32()? as usize;
            let name = r.text()?;
            let section_number = r.u16()?;
            let n = r.len(2)?;
            let scenes = (0..n).map(|_| r.u16()).collect::<Option<Vec<_>>>()?;
            panoramas.push(HeldRecord {
                record_index,
                name,
                section_number,
                scenes,
            });
        }
        let count = r.len(12)?;
        let mut scenes = Vec::with_capacity(count);
        for _ in 0..count {
            let record_index = r.u32()? as usize;
            let name = r.text()?;
            let section_number = r.u16()?;
            let n = r.len(3)?;
            let contents = (0..n)
                .map(|_| {
                    let scene = r.u16()?;
                    let flags = r.u8()?;
                    Some(SceneContent {
                        scene,
                        panorama: flags & 1 != 0,
                        local: flags & 2 != 0,
                    })
                })
                .collect::<Option<Vec<_>>>()?;
            scenes.push(RecordScenes {
                record_index,
                name,
                section_number,
                scenes: contents,
            });
        }
        Some(Self {
            records,
            panoramas,
            scenes,
        })
    }

    /// The records holding a panorama, in directory order.
    pub fn panoramas(&self) -> &[HeldRecord] {
        &self.panoramas
    }

    /// The panorama record of `record`, if it is one.
    pub fn panorama(&self, record: usize) -> Option<&HeldRecord> {
        self.panoramas
            .iter()
            .find(|panorama| panorama.record_index == record)
    }

    /// The scenes of `record` the streamer holds it for: each placing a
    /// panorama, and with the region's visible sections each placing world
    /// objects in a far row ([`crate::drivable_sections::is_far_row`]).
    fn held_scenes(
        record: &RecordScenes,
        visible: Option<&crate::drivable_sections::DrivableSections>,
    ) -> Vec<u16> {
        record
            .scenes
            .iter()
            .filter(|content| {
                content.panorama
                    || (content.local
                        && visible.is_some_and(|visible| {
                            crate::drivable_sections::is_far_row(content.scene, visible.offset)
                        }))
            })
            .map(|content| content.scene)
            .collect()
    }

    /// Every record the streamer holds by the car's request (item 90, N5),
    /// in directory order: each holding a panorama, and with the region's
    /// visible sections each holding world objects in a far row. A scene
    /// no list names is kept here and cooks to nothing.
    pub fn held(
        &self,
        visible: Option<&crate::drivable_sections::DrivableSections>,
    ) -> Vec<HeldRecord> {
        self.scenes
            .iter()
            .filter_map(|record| {
                let scenes = Self::held_scenes(record, visible);
                (!scenes.is_empty()).then(|| HeldRecord {
                    record_index: record.record_index,
                    name: record.name.clone(),
                    section_number: record.section_number,
                    scenes,
                })
            })
            .collect()
    }

    /// Whether the streamer holds `record` by the request ([`Self::held`]).
    pub fn is_held(
        &self,
        record: usize,
        visible: Option<&crate::drivable_sections::DrivableSections>,
    ) -> bool {
        self.scenes
            .iter()
            .find(|scenes| scenes.record_index == record)
            .is_some_and(|record| !Self::held_scenes(record, visible).is_empty())
    }

    pub fn load_for_bounds(
        &self,
        directory: &TrackStreamer,
        stream_path: &str,
        target_bounds: ([f32; 2], [f32; 2]),
        margin: f32,
    ) -> Result<Vec<LoadedSupplement>, String> {
        let wanted_bounds = expanded_bounds(target_bounds, margin);
        self.load_where(directory, stream_path, |_, bounds| {
            world_semantics::bounds_intersect(wanted_bounds, bounds)
        })
    }

    /// The supplements a primary record cooks from: every section with an
    /// object reaching its rectangle ([`Self::load_for_bounds`]), and every
    /// one with an object that reaches no record's rectangle and stands
    /// nearest this one's, which then draws it (`record_cook::stray_owner`).
    /// Not for a record of far rows alone, whose objects are drawn from it.
    pub fn load_for_record(
        &self,
        directory: &TrackStreamer,
        stream_path: &str,
        residency: &crate::vita_residency::VitaResidencyIndex,
        record: usize,
        visible: Option<&crate::drivable_sections::DrivableSections>,
    ) -> Result<Vec<LoadedSupplement>, String> {
        let rect = residency
            .section(record)
            .ok_or_else(|| format!("record {record} has no topology rectangle"))?
            .bounds();
        self.load_where(directory, stream_path, |supplement, bounds| {
            world_semantics::bounds_intersect(rect, bounds)
                || (!self.is_far_row_alone(supplement, visible)
                    && residency
                        .nearest_record(bounds)
                        .is_some_and(|(nearest, _)| nearest == record))
        })
    }

    /// Whether every scene of `record` that places world objects is a far
    /// row ([`crate::drivable_sections::is_far_row`]).
    fn is_far_row_alone(
        &self,
        record: usize,
        visible: Option<&crate::drivable_sections::DrivableSections>,
    ) -> bool {
        let Some(offset) = visible.map(|visible| visible.offset) else {
            return false;
        };
        self.scenes
            .iter()
            .find(|scenes| scenes.record_index == record)
            .is_some_and(|scenes| {
                scenes
                    .scenes
                    .iter()
                    .filter(|content| content.local)
                    .all(|content| crate::drivable_sections::is_far_row(content.scene, offset))
            })
    }

    /// Every section with an object `wanted` takes, by its record and its
    /// bounds in plan, read with its record's bytes.
    fn load_where(
        &self,
        directory: &TrackStreamer,
        stream_path: &str,
        wanted: impl Fn(usize, ([f32; 2], [f32; 2])) -> bool,
    ) -> Result<Vec<LoadedSupplement>, String> {
        let mut loaded = Vec::new();

        for supplemental in &self.records {
            let scenery_indices = supplemental
                .sections
                .iter()
                .filter(|section| {
                    section
                        .object_bounds
                        .iter()
                        .any(|&bounds| wanted(supplemental.record_index, bounds))
                })
                .map(|section| section.scenery_index)
                .collect::<Vec<_>>();
            if scenery_indices.is_empty() {
                continue;
            }

            let record = directory.record(supplemental.record_index).ok_or_else(|| {
                format!("supplemental record {} missing", supplemental.record_index)
            })?;
            loaded.push(LoadedSupplement {
                record_index: supplemental.record_index,
                bytes: vita_stream::read_stream_record(stream_path, record)?,
                scenery_indices,
            });
        }

        Ok(loaded)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// REPORT-cpu 2.4: the two boot indices out of the records' topology
    /// and scenery containers alone are the indices out of the whole
    /// records, for Bayview and Region G, and read a small part of them.
    #[test]
    fn the_indices_read_from_their_chunks_alone_are_the_same() {
        for (bundle, stream) in [
            ("../nfsu2/TRACKS/L4RA.BUN", "../nfsu2/TRACKS/STREAML4RA.BUN"),
            ("../nfsu2/TRACKS/L4RG.BUN", "../nfsu2/TRACKS/STREAML4RG.BUN"),
        ] {
            let Ok(bytes) = std::fs::read(bundle) else {
                continue;
            };
            let directory = crate::track_streamer::parse_track_streamer(&bytes).expect("directory");
            let mut reader = vita_stream::ChunkReader::open(stream).expect("stream");
            let mut whole_bytes = 0u64;
            let chunked = VitaSupplementIndex::build_from(&directory, 1..=0, |record| {
                whole_bytes += u64::from(record.stream_span);
                reader.chunks(record, &vita_stream::INDEX_CHUNKS)
            })
            .expect("chunked");
            let whole = VitaSupplementIndex::build_from(&directory, 1..=0, |record| {
                vita_stream::read_stream_record(stream, record)
            })
            .expect("whole");
            assert_eq!(format!("{chunked:?}"), format!("{whole:?}"), "{bundle}");
            assert!(
                reader.bytes_read * 4 < whole_bytes,
                "{bundle}: {} of {whole_bytes} bytes, {} whole",
                reader.bytes_read,
                reader.whole
            );
            eprintln!(
                "{bundle}: supplements read {} KiB of {} KiB, {} records whole",
                reader.bytes_read / 1024,
                whole_bytes / 1024,
                reader.whole
            );

            let primary = directory
                .payload_records()
                .filter(|record| {
                    vita_stream::read_stream_record(stream, record).is_ok_and(|bytes| {
                        crate::world_topology::parse_topology_header(&bytes).is_ok()
                    })
                })
                .map(|record| record.index)
                .collect::<Vec<_>>();
            let (Some(&first), Some(&last)) = (primary.first(), primary.last()) else {
                continue;
            };
            assert_eq!(primary.len(), last - first + 1, "{bundle}");
            let chunked = crate::vita_residency::VitaResidencyIndex::build_range(
                &directory,
                stream,
                first..=last,
            )
            .expect("chunked residency");
            let whole = crate::vita_residency::VitaResidencyIndex::build_range_whole(
                &directory,
                stream,
                first..=last,
            )
            .expect("whole residency");
            assert_eq!(format!("{chunked:?}"), format!("{whole:?}"), "{bundle}");
            eprintln!("{bundle}: residency over records {first} to {last} the same");

            // The supplements with the primaries not read are the same.
            let mut past_reads = 0usize;
            let mut reader = vita_stream::ChunkReader::open(stream).expect("stream");
            let past = VitaSupplementIndex::build_from(&directory, first..=last, |record| {
                past_reads += 1;
                reader.chunks(record, &vita_stream::INDEX_CHUNKS)
            })
            .expect("past");
            let all = VitaSupplementIndex::build(&directory, stream).expect("all");
            assert_eq!(format!("{past:?}"), format!("{all:?}"), "{bundle}");
            assert_eq!(
                past_reads + primary.len(),
                directory.payload_records().count(),
                "{bundle}"
            );
            eprintln!(
                "{bundle}: supplements past the primaries the same, {past_reads} records read"
            );
        }
    }

    /// Bayview's panorama records (item 90, N5): every record past the
    /// letters' collision rows that places a `PAN_` object, each installing
    /// its own scene, `M51`'s landmark beside its buildings, and `J99`, which
    /// no visible list names.
    #[test]
    fn bayview_lists_its_panorama_records() {
        const L4RA: &str = "../nfsu2/TRACKS/L4RA.BUN";
        const STREAM: &str = "../nfsu2/TRACKS/STREAML4RA.BUN";
        let Ok(bundle) = std::fs::read(L4RA) else {
            return;
        };
        let directory = crate::track_streamer::parse_track_streamer(&bundle).expect("directory");
        let index = VitaSupplementIndex::build(&directory, STREAM).expect("supplements");
        let found = index
            .panoramas()
            .iter()
            .map(|panorama| {
                assert_eq!(
                    panorama.scenes,
                    vec![panorama.section_number],
                    "{}",
                    panorama.name
                );
                panorama.name.as_str()
            })
            .collect::<Vec<_>>();
        assert_eq!(
            found,
            [
                "A98", "A99", "C98", "C99", "E94", "E95", "E96", "E97", "E98", "E99", "F99", "G97",
                "G98", "G99", "H99", "J98", "J99", "M51", "N99", "O99", "P99", "R99",
            ]
        );
        assert_eq!(
            index.panorama(282).map(|panorama| panorama.section_number),
            Some(199)
        );
        assert!(index.panorama(39).is_none());
    }

    /// Bayview's far rows (item 90, N5): every record whose containers
    /// place world objects in a row from twice the offset, the City Core's
    /// towers `M41` to `M50` among them, each its own scene; held beside
    /// the panoramas with the visible sections, none without them.
    #[test]
    fn bayview_holds_its_far_rows() {
        const L4RA: &str = "../nfsu2/TRACKS/L4RA.BUN";
        const STREAM: &str = "../nfsu2/TRACKS/STREAML4RA.BUN";
        let Ok(bundle) = std::fs::read(L4RA) else {
            return;
        };
        let directory = crate::track_streamer::parse_track_streamer(&bundle).expect("directory");
        let index = VitaSupplementIndex::build(&directory, STREAM).expect("supplements");
        let visible =
            crate::drivable_sections::DrivableSections::parse(&bundle).expect("visible sections");
        let held = index.held(Some(&visible));
        let far = held
            .iter()
            .filter(|record| index.panorama(record.record_index).is_none())
            .map(|record| {
                assert_eq!(
                    record.scenes,
                    vec![record.section_number],
                    "{}",
                    record.name
                );
                record.name.as_str()
            })
            .collect::<Vec<_>>();
        let mut expected = (41..=97)
            .filter(|row| ![49, 90, 94, 95, 96].contains(row))
            .map(|row| format!("C{row}"))
            .collect::<Vec<_>>();
        expected.extend((41..=46).map(|row| format!("D{row}")));
        expected.extend(["E43", "E49", "E50", "J41", "J42"].map(String::from));
        expected.extend((41..=50).map(|row| format!("M{row}")));
        assert_eq!(far, expected);
        assert_eq!(held.len(), far.len() + index.panoramas().len());
        assert_eq!(index.held(None), index.panoramas());
        assert!(index.is_held(374, Some(&visible)));
        assert!(!index.is_held(374, None));
        assert!(index.is_held(282, None));
    }

    #[test]
    fn expanded_bounds_cover_margin_on_both_axes() {
        assert_eq!(
            expanded_bounds(([10.0, 20.0], [30.0, 40.0]), 5.0),
            ([5.0, 15.0], [35.0, 45.0]),
        );
    }
}
