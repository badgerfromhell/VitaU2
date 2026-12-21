//! The soundtrack's files (item 170, research note N63a: `n63_files_handover_spec.json`,
//! `n63_archive_spec.json`, `n63_format_spec.json`, `n63_songs_spec.json`,
//! `n63_ambience_spec.json`): the two members of `SDATA/sdat.viv` the
//! audio manager mounts (`0x486519`), the map `pfdata/MusicSFx.mpf` (an
//! `xDFP` version 4, 6,840 bytes) and the streams `pfdata/MusicSFx.mus`
//! (125,873,408 bytes, 43 `SCHl` streams of EA Layer3, stereo, 32 kHz);
//! the executable's compiled song table (`0x7ECD80`, 27 rows of title,
//! artist, album and tag) and its ambience table (`0x7ECC10`, 31 pairs of
//! play and stop events), each joined through the map's events and nodes
//! to a stream, as the research derived them from the original bytes.
//!
//! **The map** (`0x73A878`, `0x73A8CB`..`0x73A975`): `xDFP`, version 4 at
//! `+4`; the counts at `+13` (tracks), `+14` (sections), `+15` (events),
//! `+16` (routers), `+17` (variables) and `+18` (nodes, 16 bits); the node
//! offset table at 32, signed 16-bit words times 4; a node is 16 bytes and
//! `(word1 >> 12) & 31` extra words; the event table follows the last node,
//! word aligned; an event is 16 bytes and `byte14 & 63` actions of 16; the
//! router table follows the last event; the track table is at the word
//! after the routers times 4; the sample table after the tracks' words;
//! each sample row eight bytes, the stream's offset in the `.mus` in
//! 128-byte sectors and its duration in milliseconds, `floor(1000 *
//! samples / rate)`, to the file's end.
//!
//! **The joins**: a song's play event is the song's index; an ambience
//! row's play event is the table's; each event's one play action names an
//! entry node whose structural node names a sample row, 1-based. The research
//! resolved every join (`n63_edges_spec.json`, 801 vectors); the results
//! are the constants here, checked against the packet in a test. The
//! numeric stream order is not the playlist's (N63a's limitation).

/// The archive under the game's root, and its members.
pub const ARCHIVE: &str = "SDATA/sdat.viv";
pub const MAP_MEMBER: &str = "pfdata/MusicSFx.mpf";
pub const STREAM_MEMBER: &str = "pfdata/MusicSFx.mus";
/// The map's size and the streams' (`n63_archive_spec.json`).
pub const MAP_BYTES: u32 = 6_840;
pub const STREAM_BYTES: u32 = 125_873_408;
/// The sample rows' offset unit.
pub const SECTOR: u64 = 128;
/// How many streams the map names.
pub const STREAMS: usize = 43;
/// Songs in the compiled table.
pub const SONGS: usize = 27;
/// Rows of the ambience table.
pub const AMBIENCES: usize = 31;

/// One stream as the map names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sample {
    /// Its first byte in the `.mus`.
    pub offset: u64,
    /// `floor(1000 * samples / rate)`.
    pub duration_ms: u32,
}

/// The map's tables, as far as the port reads them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Map {
    pub tracks: usize,
    pub sections: usize,
    pub events: usize,
    pub routers: usize,
    pub variables: usize,
    pub nodes: usize,
    pub samples: Vec<Sample>,
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

impl Map {
    /// The map out of its bytes, or why not.
    pub fn parse(bytes: &[u8]) -> Result<Map, String> {
        if bytes.get(..4) != Some(b"xDFP") {
            return Err("not an xDFP map".into());
        }
        if bytes.get(4) != Some(&4) {
            return Err(format!("map version {:?}, not 4", bytes.get(4)));
        }
        let count = |at: usize| {
            bytes
                .get(at)
                .copied()
                .map(usize::from)
                .ok_or("short header")
        };
        let tracks = count(13)?;
        let sections = count(14)?;
        let events = count(15)?;
        let routers = count(16)?;
        let variables = count(17)?;
        let nodes = usize::from(u16_at(bytes, 18).ok_or("short header")?);
        if nodes == 0 || events == 0 {
            return Err("a map with no nodes or events".into());
        }
        let node_table = 32;
        let node_offset = |i: usize| -> Result<usize, String> {
            let word = u16_at(bytes, node_table + 2 * i).ok_or("node table short")? as i16;
            usize::try_from(i64::from(word) * 4).map_err(|_| "negative node offset".to_string())
        };
        let last_node = node_offset(nodes - 1)?;
        let extra = ((u32_at(bytes, last_node + 4).ok_or("node short")? >> 12) & 31) as usize;
        let event_table = (last_node + 19 + extra * 4) & !3;
        let event_offset = |i: usize| -> Result<usize, String> {
            let word = u16_at(bytes, event_table + 2 * i).ok_or("event table short")? as i16;
            usize::try_from(i64::from(word) * 4).map_err(|_| "negative event offset".to_string())
        };
        let last_event = event_offset(events - 1)?;
        let actions = usize::from(bytes.get(last_event + 14).ok_or("event short")? & 63);
        let router_table = (last_event + 19 + actions * 16) & !3;
        let track_table =
            u32_at(bytes, router_table + routers * 4).ok_or("router table short")? as usize * 4;
        let sample_table = track_table + (tracks + 1) * 4;
        let end = u32_at(bytes, track_table + tracks * 4).ok_or("track table short")? as usize * 4;
        if end != bytes.len() {
            return Err(format!(
                "the map's end word says {end}, the file is {}",
                bytes.len()
            ));
        }
        if end < sample_table || (end - sample_table) % 8 != 0 {
            return Err("the sample table is not whole rows".into());
        }
        let samples = (sample_table..end)
            .step_by(8)
            .map(|at| {
                Some(Sample {
                    offset: u64::from(u32_at(bytes, at)?) * SECTOR,
                    duration_ms: u32_at(bytes, at + 4)?,
                })
            })
            .collect::<Option<Vec<_>>>()
            .ok_or("sample table short")?;
        Ok(Map {
            tracks,
            sections,
            events,
            routers,
            variables,
            nodes,
            samples,
        })
    }
}

/// Which playlist a song belongs to by its compiled tag (`0x7ECD8C` and
/// on): `FE` the front end's, `IG` the game's; the original also knows
/// `AL`, both, which no song carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tag {
    Fe,
    Ig,
}

/// One row of the compiled song table (`0x7ECD80`, 16 bytes a row).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Song {
    pub title: &'static str,
    pub artist: &'static str,
    pub album: &'static str,
    pub tag: Tag,
    /// The stream its play event reaches, 0-based (the packet's
    /// `sample_1based` less one).
    pub stream: usize,
}

const fn song(
    title: &'static str,
    artist: &'static str,
    album: &'static str,
    tag: Tag,
    sample: usize,
) -> Song {
    Song {
        title,
        artist,
        album,
        tag,
        stream: sample - 1,
    }
}

/// The 27 songs in the table's order, which is the song index the
/// playlist, the options and the save use (`n63_songs_spec.json`). The
/// titles carry the compiled quotation marks.
pub const SONG_TABLE: [Song; SONGS] = [
    song(
        "\"Riders on the Storm (Fredwreck Remix)\"",
        "Snoop Dogg feat. The Doors",
        "Need for Speed Underground 2 Exclusive",
        Tag::Fe,
        39,
    ),
    song(
        "\"I Need Speed\"",
        "Capone",
        "Need for Speed Underground 2 Exclusive",
        Tag::Fe,
        4,
    ),
    song("\"I Do\"", "Chingy", "PowerBallin'", Tag::Fe, 35),
    song(
        "\"That'z My Name\"",
        "Sly Boogy",
        "Mistaken Identity",
        Tag::Fe,
        8,
    ),
    song(
        "\"LAX\"",
        "Xzibit",
        "Weapons of Mass Destruction",
        Tag::Fe,
        40,
    ),
    song("\"Lean Back\"", "Terror Squad", "True Story", Tag::Fe, 23),
    song("\"Switch/Twitch\"", "Fluke", "Puppy", Tag::Ig, 2),
    song(
        "\"Rush Hour\"",
        "Christopher Lawrence",
        "All or Nothing",
        Tag::Ig,
        19,
    ),
    song(
        "\"Rocket Ride (Soulwax Remix)\"",
        "Felix Da Housecat",
        "Devin Dazzle & the Neon Fever",
        Tag::Ig,
        20,
    ),
    song("\"Hard EBM\"", "Sin", "Errare Digital EST", Tag::Ig, 38),
    song(
        "\"Mind Killer (Jagz Kooner Remix)\"",
        "FREELAND",
        "Now & Them",
        Tag::Ig,
        33,
    ),
    song(
        "\"Nothing But You (Cirrus Remix)\"",
        "Paul Van Dyk",
        "Reflections",
        Tag::Ig,
        34,
    ),
    song(
        "\"E-Ville\"",
        "Sonic Animation",
        "Reality By Deception",
        Tag::Ig,
        30,
    ),
    song(
        "\"The Death & Resurrection Show\"",
        "Killing Joke",
        "Killing Joke",
        Tag::Ig,
        9,
    ),
    song(
        "\"Give it All\"",
        "Rise Against",
        "Siren Song of the Counter Culture",
        Tag::Ig,
        5,
    ),
    song(
        "\"Scavenger\"",
        "Killradio",
        "Raised on Whipped Cream",
        Tag::Ig,
        6,
    ),
    song(
        "\"Notice of Eviction\"",
        "The Bronx",
        "The Bronx",
        Tag::Ig,
        3,
    ),
    song(
        "\"No W\"",
        "Ministry",
        "Houses of the Mol\u{e9}",
        Tag::Ig,
        31,
    ),
    song(
        "\"In My Head\"",
        "Queens of the Stone Age",
        "Lullabies to Paralyze",
        Tag::Ig,
        37,
    ),
    song("\"Determined\"", "Mudvayne", "", Tag::Ig, 36),
    song(
        "\"I Am Weightless\"",
        "Septembre",
        "Rule 3: Conceal Your Intentions",
        Tag::Ig,
        7,
    ),
    song(
        "\"Crashing Foreign Cars\"",
        "Helmet",
        "Size Matters",
        Tag::Ig,
        10,
    ),
    song(
        "\"Back on a Mission\"",
        "Cirrus",
        "Back on a Mission",
        Tag::Ig,
        11,
    ),
    song(
        "\"Black Betty\"",
        "SpiderBait",
        "Tonight Alright",
        Tag::Ig,
        18,
    ),
    song("\"Nobody\"", "Skindred", "Babylon", Tag::Ig, 22),
    song("\"Skeptic\"", "Snapcase", "Bright Flashes", Tag::Ig, 21),
    song(
        "\"The Celebration Song\"",
        "Unwritten Law",
        "The Way",
        Tag::Ig,
        32,
    ),
];

/// The ambience table (`0x7ECC10`, eight bytes a row: the play event and
/// the stop event, `0xFFFFFFFF` a disabled row): each row's stream,
/// 0-based, `None` for the four disabled rows (15, 17, 18, 19). A row is
/// chosen by the regional `Ambience` grid's value in the world
/// (`music_ambience`) and by the front end's scene (`fe_ambience`).
pub const AMBIENCE_TABLE: [Option<usize>; AMBIENCES] = [
    Some(0),
    Some(16),
    Some(0),
    Some(0),
    Some(12),
    Some(15),
    Some(25),
    Some(42),
    Some(0),
    Some(14),
    Some(0),
    Some(0),
    Some(0),
    Some(0),
    Some(0),
    None,
    Some(41),
    None,
    None,
    None,
    Some(12),
    Some(23),
    Some(11),
    Some(28),
    Some(27),
    Some(13),
    Some(26),
    Some(24),
    Some(40),
    Some(13),
    Some(13),
];

/// Row `index`'s stream, none for a disabled or absent row.
pub fn ambience_stream(index: usize) -> Option<usize> {
    AMBIENCE_TABLE.get(index).copied().flatten()
}

/// Which shop a front end scene is, as `0x46B330` tells them apart: the
/// car customisation at Megalow's (`CC_MEGALOW`), a body shop
/// (`SH_BODYSHOP`, `SH_BODYSHOP_01`), or any other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeShop {
    Megalow,
    BodyShop,
    Other,
}

/// The front end's ambience row for a scene (`0x46B330`, the research's
/// `n63_ambience_spec.json` `front_end` vectors): 28 with no scene
/// expected; 29 while a scene is expected but has no pointer or is not
/// loaded; else by the loaded scene file's name, 28 for one not known.
/// The parts shop's row differs at a body shop, the performance shop's
/// at Megalow's.
pub fn fe_ambience(scene: bool, name: Option<&str>, loaded: bool, shop: FeShop) -> usize {
    if !scene {
        return 28;
    }
    let Some(name) = name.filter(|_| loaded) else {
        return 29;
    };
    match name.to_ascii_lowercase().as_str() {
        "carlot01.bin" => 23,
        "audioshop01.bin" => 22,
        "paintshop01.bin" => 27,
        "partsshop01.bin" => {
            if shop == FeShop::BodyShop {
                23
            } else {
                25
            }
        }
        "perfshop01.bin" => {
            if shop == FeShop::Megalow {
                24
            } else {
                26
            }
        }
        "crib01.bin" => 29,
        _ => 28,
    }
}

/// One member of the BIG4 archive.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    pub name: String,
    pub offset: u32,
    pub size: u32,
}

fn u32_be(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

/// A BIG4 archive's directory (as `nis_audio` reads the same file for
/// the speech set): the count big-endian at `+8`, the header's end at
/// `+12`, then `{offset, size, name, a NUL}` from `+16`, big-endian.
pub fn directory<R: std::io::Read + std::io::Seek>(reader: &mut R) -> Option<Vec<Member>> {
    let mut head = [0u8; 16];
    reader.seek(std::io::SeekFrom::Start(0)).ok()?;
    reader.read_exact(&mut head).ok()?;
    if &head[..4] != b"BIG4" {
        return None;
    }
    let count = u32_be(&head, 8)? as usize;
    let end = u32_be(&head, 12)? as usize;
    let mut table = vec![0u8; end.checked_sub(16)?.min(1 << 20)];
    reader.read_exact(&mut table).ok()?;
    let mut members = Vec::with_capacity(count.min(4096));
    let mut at = 0;
    for _ in 0..count {
        let offset = u32_be(&table, at)?;
        let size = u32_be(&table, at + 4)?;
        let name_end = at + 8 + table.get(at + 8..)?.iter().position(|&b| b == 0)?;
        let name = String::from_utf8_lossy(&table[at + 8..name_end]).into_owned();
        members.push(Member { name, offset, size });
        at = name_end + 1;
    }
    Some(members)
}

/// A member by name.
pub fn member<'a>(members: &'a [Member], name: &str) -> Option<&'a Member> {
    members
        .iter()
        .find(|member| member.name.eq_ignore_ascii_case(name))
}

/// The two music members and the map parsed, out of the archive at
/// `path`: the streams' member and the map.
pub fn open(path: &str) -> Result<(std::fs::File, Member, Map), String> {
    let mut file = std::fs::File::open(path).map_err(|error| format!("{path}: {error}"))?;
    let members = directory(&mut file).ok_or_else(|| format!("{path}: not a BIG4 archive"))?;
    let mus = member(&members, STREAM_MEMBER)
        .cloned()
        .ok_or_else(|| format!("{path}: no {STREAM_MEMBER}"))?;
    let map_member = member(&members, MAP_MEMBER)
        .cloned()
        .ok_or_else(|| format!("{path}: no {MAP_MEMBER}"))?;
    if map_member.size != MAP_BYTES {
        return Err(format!(
            "{MAP_MEMBER} is {} bytes, not {MAP_BYTES}",
            map_member.size
        ));
    }
    let mut bytes = vec![0u8; map_member.size as usize];
    use std::io::{Read, Seek, SeekFrom};
    file.seek(SeekFrom::Start(u64::from(map_member.offset)))
        .and_then(|_| file.read_exact(&mut bytes))
        .map_err(|error| format!("{MAP_MEMBER}: {error}"))?;
    let map = Map::parse(&bytes)?;
    if map.samples.len() != STREAMS {
        return Err(format!(
            "the map names {} streams, not {STREAMS}",
            map.samples.len()
        ));
    }
    Ok((file, mus, map))
}

/// Stream `index`'s first byte in the archive and the byte past its
/// last, the next stream's start or the member's end.
pub fn stream_bounds(mus: &Member, map: &Map, index: usize) -> Option<(u64, u64)> {
    let base = u64::from(mus.offset);
    let start = base + map.samples.get(index)?.offset;
    let end = map
        .samples
        .get(index + 1)
        .map_or(base + u64::from(mus.size), |next| base + next.offset);
    Some((start, end))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn original(name: &str) -> Option<Vec<u8>> {
        std::fs::read(format!("../nfsu2/{name}")).ok()
    }

    /// The map read out of the original archive parses to the packet's
    /// counts, tables and every stream's offset and duration.
    #[test]
    fn the_original_map_reads_as_the_packet_says() {
        let Some(archive) = original(ARCHIVE) else {
            return;
        };
        let mut cursor = std::io::Cursor::new(&archive);
        let entries = directory(&mut cursor).unwrap();
        let map_entry = member(&entries, MAP_MEMBER).unwrap();
        assert_eq!((map_entry.offset, map_entry.size), (182_716_224, MAP_BYTES));
        let mus_entry = member(&entries, STREAM_MEMBER).unwrap();
        assert_eq!(
            (mus_entry.offset, mus_entry.size),
            (56_842_816, STREAM_BYTES)
        );
        let start = map_entry.offset as usize;
        let map = Map::parse(&archive[start..start + MAP_BYTES as usize]).unwrap();
        assert_eq!(
            (
                map.tracks,
                map.sections,
                map.events,
                map.routers,
                map.variables,
                map.nodes
            ),
            (1, 3, 79, 0, 0, 162)
        );
        assert_eq!(map.samples.len(), STREAMS);
        assert_eq!(
            map.samples[0],
            Sample {
                offset: 0,
                duration_ms: 147_673
            }
        );
        assert_eq!(map.samples[1].offset, 2_408_064);
        assert_eq!(map.samples[42].offset, 124_366_848);
    }

    #[test]
    fn a_map_with_the_wrong_magic_is_refused() {
        assert!(Map::parse(b"xDFQ\x04").is_err());
        assert!(Map::parse(b"xDFP\x03").is_err());
    }
}
