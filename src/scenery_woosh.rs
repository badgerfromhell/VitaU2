//! The scenery's wooshes (item 38): the lamp posts, pillars, traffic lights,
//! freeway signs and trees the player's car sweeps past, from the lists the
//! original keeps for them in each stream section.
//!
//! - **The data**: a section's record ends with a chunk `0x80036000`: a
//!   header (`0x36001`, its section and count), a box tree (`0x36002`, a
//!   16-byte head and 48-byte nodes: centre, `+0xE` a count, negative in a
//!   leaf, half, up to ten indices) and the spheres (`0x36003`, 32 bytes:
//!   id, type `0x10007`, a name's hash, place and a radius of 12 m).
//! - **The trigger**: every car update (`0x609CE0`, `0x5F5580`) asks with
//!   the car's place 0.15 s on, in the section of the collision it drives
//!   over (`+0x5CC`). `0x5E03B0` finds the one leaf holding the point
//!   (`0x5747E0`: the first of each node's children whose box does, the
//!   edges in) and takes its spheres the point is strictly inside.
//! - **The kind** (`0x459000`): a lamp post, pillar, traffic light or
//!   freeway sign is a woosh of kind 5 and a tree one of kind 1, at the
//!   car's own speed and the sphere's place; any other name none. Only the
//!   player's own car asks, and only while the race drives (stage 4), the
//!   world outside a race included.
//!
//! The receivers, the patterns and the levels are `world_sounds`'.
//!
//! The original holds the lists with the sections it streams. The cooked
//! records do not carry them, so [`Loader`] reads the few hundred bytes of a
//! section's from its record's end on a thread of its own when the car comes
//! into it (ours); a section whose list is still on its way is silent.

use std::sync::mpsc::{Receiver, Sender};

/// The chunk, its header, its tree and its spheres.
pub const CHUNK: u32 = 0x8003_6000;
const HEADER: u32 = 0x0003_6001;
const TREE: u32 = 0x0003_6002;
const SPHERES: u32 = 0x0003_6003;
/// A sphere's type the car's sound object hears (`0x5F56A9`).
pub const TYPE: u32 = 0x0001_0007;
/// `0x5F5580`: how far on, seconds, the car's place is asked for.
pub const AHEAD: f32 = 0.15;

/// The names `0x459000` knows, hashed as the file's (`33 h + c` from
/// `0xFFFFFFFF`), and the kind of each.
const KINDS: [(u32, i32); 5] = [
    (0xF40A_48EF, 5), // LAMPPOST
    (0x72F6_6B23, 5), // PILLAR
    (0xB6BD_9C95, 5), // TRAFFIC_LIGHT
    (0xF3AB_E1C2, 5), // FREEWAY_SIGN
    (0x001D_5D4F, 1), // TREE
];

/// The woosh a sphere's name makes, none for a name the sound does not know.
pub fn kind_of(name: u32) -> Option<i32> {
    KINDS
        .iter()
        .find(|(hash, _)| *hash == name)
        .map(|&(_, kind)| kind)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Node {
    centre: [f32; 3],
    half: [f32; 3],
    /// Children while positive, a leaf's spheres while not.
    count: i16,
    indices: [i16; 10],
}

impl Node {
    /// `0x5746E0`: inside or on the box.
    fn holds(&self, point: [f32; 3]) -> bool {
        (0..3).all(|k| (point[k] - self.centre[k]).abs() <= self.half[k])
    }
}

/// A sphere of the list.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sphere {
    pub kind: u32,
    pub name: u32,
    pub at: [f32; 3],
    pub radius: f32,
}

/// One section's list.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Section {
    pub nodes: Vec<Node>,
    pub spheres: Vec<Sphere>,
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn i16_at(bytes: &[u8], at: usize) -> Option<i16> {
    Some(i16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn f32_at(bytes: &[u8], at: usize) -> Option<f32> {
    u32_at(bytes, at).map(f32::from_bits)
}

fn point_at(bytes: &[u8], at: usize) -> Option<[f32; 3]> {
    Some([
        f32_at(bytes, at)?,
        f32_at(bytes, at + 4)?,
        f32_at(bytes, at + 8)?,
    ])
}

impl Section {
    /// The list in `tail`, the end of a record, whose first byte is `base`
    /// in the stream: the chunk that ends exactly where the record does.
    /// `section` is the record's, which the list's own header repeats. None
    /// when no such chunk begins in the tail.
    pub fn parse(tail: &[u8], base: u64, section: u32) -> Option<Section> {
        let start = (0..tail.len().saturating_sub(8)).step_by(4).find(|&at| {
            u32_at(tail, at) == Some(CHUNK)
                && u32_at(tail, at + 4).map(|size| at + 8 + size as usize) == Some(tail.len())
        })?;
        let mut out = Section::default();
        let (mut headed, mut nodes, mut spheres) = (None, None, None);
        let mut at = start + 8;
        while at + 8 <= tail.len() {
            let (id, size) = (u32_at(tail, at)?, u32_at(tail, at + 4)? as usize);
            let end = at + 8 + size;
            // A chunk's payload is on the next 16 bytes of the file.
            let payload = (((base + at as u64 + 0x17) & !15) - base) as usize;
            match id {
                HEADER => headed = Some((u32_at(tail, payload + 0xC)?, payload)),
                TREE => nodes = Some((payload, end)),
                SPHERES => spheres = Some((payload, end)),
                _ => {}
            }
            at = end;
        }
        let ((number, header), (nodes, _), (spheres, spheres_end)) = (headed?, nodes?, spheres?);
        if number != section {
            return None;
        }
        let count = u32_at(tail, header + 0x10)? as usize;
        if spheres + count * 32 > spheres_end {
            return None;
        }
        for k in 0..count {
            let row = spheres + k * 32;
            out.spheres.push(Sphere {
                kind: u32_at(tail, row + 4)?,
                name: u32_at(tail, row + 8)?,
                at: point_at(tail, row + 0x10)?,
                radius: f32_at(tail, row + 0x1C)?,
            });
        }
        let count = i16_at(tail, nodes + 8)?.max(0) as usize;
        for k in 0..count {
            let row = nodes + 16 + k * 48;
            let mut indices = [0i16; 10];
            for (n, index) in indices.iter_mut().enumerate() {
                *index = i16_at(tail, row + 0x1C + 2 * n)?;
            }
            out.nodes.push(Node {
                centre: point_at(tail, row)?,
                half: point_at(tail, row + 0x10)?,
                count: i16_at(tail, row + 0xE)?,
                indices,
            });
        }
        Some(out)
    }

    /// A list of named spheres in one leaf, for the tests and `soundsweep`.
    #[allow(dead_code)]
    pub fn of(spheres: &[([f32; 3], u32)]) -> Section {
        let mut indices = [0; 10];
        for (index, k) in indices.iter_mut().zip(0..spheres.len()) {
            *index = k as i16;
        }
        Section {
            nodes: vec![Node {
                centre: [0.0; 3],
                half: [1_000.0; 3],
                count: -(spheres.len() as i16),
                indices,
            }],
            spheres: spheres
                .iter()
                .map(|&(at, name)| Sphere {
                    kind: TYPE,
                    name,
                    at,
                    radius: 12.0,
                })
                .collect(),
        }
    }

    /// `0x5747E0`: the leaf holding `point`, the first of each node's
    /// children that does, a branch left again when none below it has one.
    fn leaf(&self, point: [f32; 3]) -> Option<&Node> {
        let root = self.nodes.first().filter(|node| node.holds(point))?;
        self.below(root, point, 0)
    }

    fn below<'a>(&'a self, node: &'a Node, point: [f32; 3], depth: usize) -> Option<&'a Node> {
        if node.count <= 0 {
            return Some(node);
        }
        // The files' trees are a few deep; a loop in a damaged one ends.
        if depth > 16 {
            return None;
        }
        node.indices
            .iter()
            .take(node.count as usize)
            .filter_map(|&index| self.nodes.get(usize::try_from(index).ok()?))
            .filter(|child| child.holds(point))
            .find_map(|child| self.below(child, point, depth + 1))
    }

    /// `0x5E03B0`: the spheres `point` is strictly inside, in its leaf's
    /// order.
    pub fn around(&self, point: [f32; 3]) -> impl Iterator<Item = &Sphere> + '_ {
        let leaf = self.leaf(point);
        let count = leaf.map_or(0, |leaf| usize::from(leaf.count.unsigned_abs()));
        leaf.into_iter()
            .flat_map(move |leaf| leaf.indices.iter().take(count))
            .filter_map(|&index| self.spheres.get(usize::try_from(index).ok()?))
            .filter(move |sphere| {
                let d: f32 = (0..3).map(|k| (sphere.at[k] - point[k]).powi(2)).sum();
                sphere.radius * sphere.radius > d
            })
    }
}

/// Where the car's update asks (`0x5F5580`): its place 0.15 s on.
pub fn asked(position: [f32; 3], velocity: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|k| position[k] + AHEAD * velocity[k])
}

/// A section's record in the stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub section: u32,
    pub offset: u32,
    pub span: u32,
}

/// The directory's rows a list can come from.
pub fn rows(directory: &crate::track_streamer::TrackStreamer) -> Vec<Row> {
    directory
        .payload_records()
        .map(|record| Row {
            section: record.section_number,
            offset: record.stream_offset,
            span: record.stream_span,
        })
        .collect()
}

/// How much of a record's end is read for its list: most begin in the last
/// 4 KiB and the longest of the six maps is 9,712 bytes.
const TAILS: [u32; 2] = [4 * 1024, 12 * 1024];

/// `row`'s list, none for a record without one.
pub fn read(stream: &str, row: Row) -> Result<Option<Section>, String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = crate::vita_stream::open(stream)?;
    let end = u64::from(row.offset) + u64::from(row.span);
    let mut last = 0;
    for tail in TAILS {
        let tail = tail.min(row.span);
        if tail == last {
            break;
        }
        last = tail;
        let base = end - u64::from(tail);
        let mut bytes = vec![0u8; tail as usize];
        file.seek(SeekFrom::Start(base))
            .and_then(|_| file.read_exact(&mut bytes))
            .map_err(|e| format!("section {}'s wooshes in {stream}: {e}", row.section))?;
        if let Some(section) = Section::parse(&bytes, base, row.section) {
            return Ok(Some(section));
        }
    }
    Ok(None)
}

/// How many sections' lists are kept, the ones the car came into last: a
/// road along a border goes to and fro between two.
const KEPT: usize = 4;

/// What the thread sends back: the section and its list.
type Loaded = (u32, Result<Option<Section>, String>);

/// The lists of the sections the car drives over, read behind the frame.
pub struct Loader {
    rows: Vec<Row>,
    asks: Option<Sender<Row>>,
    loaded: Receiver<Loaded>,
    /// The section asked for and not back yet.
    waiting: Option<u32>,
    /// The section and its list, none for one with nothing to say, the
    /// newest last.
    kept: Vec<(u32, Option<Section>)>,
    /// The first refusal, for the run log.
    refused: Option<String>,
    reported: bool,
}

impl Loader {
    /// A thread over `stream`, which `place` puts on its cores as it starts.
    /// Without one (it could not start) every section is silent.
    pub fn new(stream: &str, rows: Vec<Row>, place: fn()) -> Loader {
        let (asks, asked) = std::sync::mpsc::channel::<Row>();
        let (sends, loaded) = std::sync::mpsc::channel::<Loaded>();
        let stream = stream.to_string();
        let thread = std::thread::Builder::new()
            .name("scenery-woosh".to_string())
            .stack_size(64 * 1024)
            .spawn(move || {
                place();
                while let Ok(row) = asked.recv() {
                    if sends.send((row.section, read(&stream, row))).is_err() {
                        break;
                    }
                }
            });
        Loader {
            rows,
            asks: thread.is_ok().then_some(asks),
            loaded,
            waiting: None,
            kept: Vec::with_capacity(KEPT),
            refused: thread.err().map(|e| format!("no thread: {e}")),
            reported: false,
        }
    }

    fn keep(&mut self, section: u32, list: Option<Section>) {
        if self.kept.len() >= KEPT {
            self.kept.remove(0);
        }
        self.kept.push((section, list));
    }

    /// The list of `section`, asked for when it is not here yet.
    pub fn section(&mut self, section: u32) -> Option<&Section> {
        while let Ok((number, list)) = self.loaded.try_recv() {
            self.waiting = None;
            let list = list.unwrap_or_else(|error| {
                self.refused.get_or_insert(error);
                None
            });
            self.keep(number, list);
        }
        if let Some(at) = self.kept.iter().position(|(number, _)| *number == section) {
            return self.kept[at].1.as_ref();
        }
        if self.waiting.is_none() {
            let row = self.rows.iter().find(|row| row.section == section).copied();
            match (row, self.asks.as_ref()) {
                (Some(row), Some(asks)) if asks.send(row).is_ok() => self.waiting = Some(section),
                _ => self.keep(section, None),
            }
        }
        None
    }

    /// The first refusal, once.
    pub fn take_refusal(&mut self) -> Option<&str> {
        if self.reported {
            return None;
        }
        self.reported = self.refused.is_some();
        self.refused.as_deref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{track_region, track_streamer};

    fn hash(name: &str) -> u32 {
        name.bytes().fold(u32::MAX, |h, c| {
            h.wrapping_mul(33).wrapping_add(u32::from(c))
        })
    }

    #[test]
    fn the_names_are_the_files_hashes() {
        for (name, kind) in [
            ("LAMPPOST", Some(5)),
            ("PILLAR", Some(5)),
            ("TRAFFIC_LIGHT", Some(5)),
            ("FREEWAY_SIGN", Some(5)),
            ("TREE", Some(1)),
            ("BUSH", None),
        ] {
            assert_eq!(kind_of(hash(name)), kind, "{name}");
        }
    }

    /// Each map's lists: how many sections have one, its spheres and nodes;
    /// every sphere of the type the car hears and 12 m, every index inside
    /// its table.
    #[test]
    fn every_maps_lists_read() {
        let expected = [
            ("L4RA", 251, 4_216, 5_322),
            ("L4RB", 13, 399, 0),
            ("L4RC", 15, 316, 0),
            ("L4RD", 252, 4_230, 0),
            ("L4RF", 8, 340, 0),
            ("L4RG", 10, 574, 0),
        ];
        let mut maps = 0;
        for region in track_region::HELD {
            let host = |path: &str| path.replace("ux0:data/nfsu2/", "../nfsu2/");
            let Ok(bundle) = std::fs::read(host(region.bundle)) else {
                return;
            };
            let Some(&(_, sections, spheres, nodes)) =
                expected.iter().find(|row| row.0 == region.name)
            else {
                continue;
            };
            maps += 1;
            let directory = track_streamer::parse_track_streamer(&bundle).expect("directory");
            let mut seen = (0, 0, 0);
            let mut kinds = std::collections::BTreeMap::new();
            for row in rows(&directory) {
                let Some(list) = read(&host(region.stream), row).expect("the stream") else {
                    continue;
                };
                seen.0 += 1;
                seen.1 += list.spheres.len();
                seen.2 += list.nodes.len();
                for sphere in &list.spheres {
                    assert_eq!((sphere.kind, sphere.radius), (TYPE, 12.0));
                    *kinds.entry(kind_of(sphere.name)).or_insert(0) += 1;
                }
                for node in &list.nodes {
                    let limit = if node.count > 0 {
                        list.nodes.len()
                    } else {
                        list.spheres.len()
                    };
                    let used = usize::from(node.count.unsigned_abs());
                    assert!(used <= 10);
                    assert!(node.indices[..used]
                        .iter()
                        .all(|&index| (0..limit as i16).contains(&index)));
                }
            }
            eprintln!("{}: {seen:?} {kinds:?}", region.name);
            assert_eq!((seen.0, seen.1), (sections, spheres), "{}", region.name);
            if nodes > 0 {
                assert_eq!(seen.2, nodes, "{}", region.name);
            }
        }
        assert!(maps >= 5, "{maps} maps");
    }

    fn sphere(x: f32) -> Sphere {
        Sphere {
            kind: TYPE,
            name: hash("PILLAR"),
            at: [x, 0.0, 0.0],
            radius: 12.0,
        }
    }

    fn node(x: f32, half: f32, count: i16, used: &[i16]) -> Node {
        let mut indices = [0; 10];
        indices[..used.len()].copy_from_slice(used);
        Node {
            centre: [x, 0.0, 0.0],
            half: [half; 3],
            count,
            indices,
        }
    }

    /// The first leaf holding the point alone is read, a sphere of another
    /// one unheard though the point is inside it; a sphere's edge is
    /// outside, a box's inside.
    #[test]
    fn one_leaf_is_asked() {
        let list = Section {
            nodes: vec![
                node(0.0, 50.0, 2, &[1, 2]),
                node(-25.0, 25.0, -1, &[0]),
                node(25.0, 25.0, -2, &[1, 2]),
            ],
            spheres: vec![sphere(-5.0), sphere(5.0), sphere(20.0)],
        };
        let at = |x: f32| -> Vec<f32> {
            list.around([x, 0.0, 0.0])
                .map(|sphere| sphere.at[0])
                .collect()
        };
        assert_eq!(at(0.0), [-5.0]);
        assert_eq!(at(0.1), [5.0]);
        assert_eq!(at(8.1), [5.0, 20.0]);
        assert_eq!(at(17.0), [20.0]);
        assert_eq!(at(50.0), []);
        assert_eq!(at(51.0), []);
    }

    /// The thread's list comes a call or more later and is kept; a section
    /// the map has no record of is silent and not asked again.
    #[test]
    fn a_section_is_read_behind_the_frame() {
        let region = track_region::HELD[0];
        let host = |path: &str| path.replace("ux0:data/nfsu2/", "../nfsu2/");
        let Ok(bundle) = std::fs::read(host(region.bundle)) else {
            return;
        };
        let directory = track_streamer::parse_track_streamer(&bundle).expect("directory");
        let rows = rows(&directory);
        let wanted = rows
            .iter()
            .copied()
            .find(|&row| {
                read(&host(region.stream), row)
                    .unwrap()
                    .is_some_and(|list| !list.spheres.is_empty())
            })
            .expect("a list");
        let mut loader = Loader::new(&host(region.stream), rows, || {});
        assert!(loader.section(wanted.section).is_none());
        let mut found = false;
        for _ in 0..500 {
            std::thread::sleep(std::time::Duration::from_millis(5));
            found = loader
                .section(wanted.section)
                .is_some_and(|list| !list.spheres.is_empty());
            if found {
                break;
            }
        }
        assert!(found);
        assert!(loader.section(60_000).is_none());
        assert_eq!(loader.waiting, None);
        assert!(loader.take_refusal().is_none());

        let mut absent = Loader::new("../nfsu2/TRACKS/absent.BUN", vec![wanted], || {});
        for _ in 0..500 {
            absent.section(wanted.section);
            if absent.take_refusal().is_some() {
                assert!(absent.take_refusal().is_none());
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("no refusal");
    }
}
