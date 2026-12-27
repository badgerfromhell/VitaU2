use crate::track_streamer::TrackStreamerRecord;

use std::cell::RefCell;
use std::fs::File;

use std::io::{BufReader, Read, Seek, SeekFrom, Write};
use std::sync::{Arc, Mutex};

/// A record's top-level scenery containers and topology: what the boot's
/// two indices read of each record (`vita_residency`, `vita_supplements`).
pub const INDEX_CHUNKS: [u32; 2] = [0x8003_4100, 0x8003_4130];

/// Reads chosen top-level chunks of a stream's records, the stream opened
/// once (REPORT-cpu 2.4: Bayview's boot read 167 MiB, ~150 of it for two
/// indices that use a record's scenery and topology alone).
#[allow(dead_code)]
pub struct ChunkReader {
    path: String,
    reader: BufReader<Box<dyn Source>>,
    /// Where the reader stands in the stream.
    at: u64,
    /// Bytes read from the card, and records read whole.
    pub bytes_read: u64,
    pub whole: usize,
}

#[allow(dead_code)]
impl ChunkReader {
    /// Small: between the chunks it reads it reads only their headers.
    const BUFFER: usize = 512;

    pub fn open(stream_path: &str) -> Result<Self, String> {
        let file = open(stream_path)?;
        Ok(Self {
            path: stream_path.to_string(),
            reader: BufReader::with_capacity(Self::BUFFER, file),
            at: 0,
            bytes_read: 0,
            whole: 0,
        })
    }

    fn go_to(&mut self, at: u64) -> Result<(), String> {
        if at != self.at {
            self.reader
                .seek_relative(at as i64 - self.at as i64)
                .map_err(|e| format!("seek {} to 0x{:08X}: {}", self.path, at, e))?;
            self.at = at;
        }
        Ok(())
    }

    fn read(&mut self, bytes: &mut [u8]) -> Result<(), String> {
        self.reader.read_exact(bytes).map_err(|e| {
            format!(
                "read {} bytes @ 0x{:08X} of {}: {}",
                bytes.len(),
                self.at,
                self.path,
                e
            )
        })?;
        self.at += bytes.len() as u64;
        self.bytes_read += bytes.len() as u64;
        Ok(())
    }

    /// The record's top-level chunks of the `wanted` ids, each with its
    /// header, end to end in the record's order: what a walk of the
    /// record's top-level chunks finds of those ids, without reading the
    /// rest (the solids and textures that are most of a record). The
    /// others' headers are read to step over them. A record whose chunks do
    /// not end exactly at its span is read whole, so a parser sees what it
    /// always saw.
    pub fn chunks(
        &mut self,
        record: &TrackStreamerRecord,
        wanted: &[u32],
    ) -> Result<Vec<u8>, String> {
        let (start, span) = (
            u64::from(record.stream_offset),
            u64::from(record.stream_span),
        );
        let mut out = Vec::new();
        let mut p = 0u64;
        while p + 8 <= span {
            self.go_to(start + p)?;
            let mut header = [0u8; 8];
            self.read(&mut header)?;
            let id = u32::from_le_bytes(header[0..4].try_into().unwrap());
            let size = u64::from(u32::from_le_bytes(header[4..8].try_into().unwrap()));
            let end = p + 8 + size;
            if end > span {
                break;
            }
            if wanted.contains(&id) {
                let from = out.len();
                out.extend_from_slice(&header);
                out.resize(from + 8 + size as usize, 0);
                self.read(&mut out[from + 8..])?;
            }
            p = end;
        }
        if p != span {
            self.whole += 1;
            return self.whole_record(record);
        }
        Ok(out)
    }

    /// The record's bytes, all of them.
    pub fn whole_record(&mut self, record: &TrackStreamerRecord) -> Result<Vec<u8>, String> {
        self.go_to(u64::from(record.stream_offset))?;
        let mut bytes = vec![0u8; record.stream_span as usize];
        self.read(&mut bytes)?;
        Ok(bytes)
    }
}

pub fn read_stream_record(
    stream_path: &str,
    record: &TrackStreamerRecord,
) -> Result<Vec<u8>, String> {
    read_stream_head(stream_path, record, usize::MAX)
}

/// The record's first `most` bytes, or all of them where it is shorter.
pub fn read_stream_head(
    stream_path: &str,
    record: &TrackStreamerRecord,
    most: usize,
) -> Result<Vec<u8>, String> {
    let mut file = open(stream_path)?;

    file.seek(SeekFrom::Start(record.stream_offset as u64))
        .map_err(|e| {
            format!(
                "seek {} to 0x{:08X}: {}",
                stream_path, record.stream_offset, e
            )
        })?;

    let mut bytes = vec![0u8; most.min(record.stream_span as usize)];

    file.read_exact(&mut bytes).map_err(|e| {
        format!(
            "read {} bytes @ 0x{:08X}: {}",
            bytes.len(),
            record.stream_offset,
            e
        )
    })?;

    Ok(bytes)
}

// ---------------------------------------------------------------------
// The stream's excerpt (ours)
// ---------------------------------------------------------------------
//
// A region's stream (`STREAML4RA.BUN`) is read at every load for what the
// cooked records do not carry: the shared texture pool (Y0), the auxiliary
// banks, the boot's two indices' chunks, the records the texture animations
// read beside Y0, the dyno's roller and the ends of the records holding the
// scenery's wooshes. The cook writes those bytes, as the
// stream holds them, beside its records (`STREAML4RA.vsx`), so a card with
// the cook needs no stream. The original file, where it is, is always read
// first; a read the excerpt does not hold is an error naming its offset.

/// What a stream read is served from: the original file, its excerpt, or
/// (cooking) the original with its reads noted.
pub trait Source: Read + Seek + Send {}
impl<T: Read + Seek + Send> Source for T {}

/// The excerpt file's magic and version.
pub const EXCERPT_MAGIC: [u8; 8] = *b"NFSU2VSX";
pub const EXCERPT_VERSION: u32 = 1;
const EXCERPT_HEAD: u64 = 32;

/// `STREAML4RA.vsx` for `.../STREAML4RA.BUN`.
pub fn excerpt_name(stream_path: &str) -> String {
    let name = file_name(stream_path);
    let stem = name
        .rsplit_once('.')
        .map_or(name.as_str(), |(stem, _)| stem);
    format!("{stem}.vsx")
}

fn file_name(path: &str) -> String {
    path.rsplit(['/', '\\']).next().unwrap_or(path).to_string()
}

fn same_file(a: &str, b: &str) -> bool {
    file_name(a).eq_ignore_ascii_case(&file_name(b))
}

/// FNV-1a over the region's bundle (`L4RA.BUN`), whose directory names the
/// stream's records: an excerpt is of the install whose bundle it was cut
/// against.
pub fn bundle_key(bundle: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for &byte in bundle {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

struct Excerpt {
    path: String,
    stream: String,
    stream_len: u64,
    /// `(stream offset, bytes, offset in the excerpt)`, by stream offset.
    ranges: Vec<(u64, u64, u64)>,
}

static EXCERPTS: Mutex<Vec<Arc<Excerpt>>> = Mutex::new(Vec::new());

fn excerpt_for(stream_path: &str) -> Option<Arc<Excerpt>> {
    let excerpts = EXCERPTS.lock().ok()?;
    excerpts
        .iter()
        .find(|excerpt| same_file(&excerpt.stream, stream_path))
        .cloned()
}

/// What [`attach_excerpt`] found.
pub struct ExcerptInfo {
    pub ranges: usize,
    pub bytes: u64,
    pub stream_len: u64,
}

/// Serves `stream_path`'s reads from the excerpt at `excerpt_path` while the
/// stream itself is absent. `bundle` is the region's bundle as read: an
/// excerpt cut against another refuses.
pub fn attach_excerpt(
    stream_path: &str,
    excerpt_path: &str,
    bundle: &[u8],
) -> Result<ExcerptInfo, String> {
    let mut file = File::open(excerpt_path).map_err(|e| format!("open {excerpt_path}: {e}"))?;
    let mut head = [0u8; EXCERPT_HEAD as usize];
    file.read_exact(&mut head)
        .map_err(|e| format!("{excerpt_path}: {e}"))?;
    let word = |at: usize| u32::from_le_bytes(head[at..at + 4].try_into().unwrap());
    let long = |at: usize| u64::from_le_bytes(head[at..at + 8].try_into().unwrap());
    if head[..8] != EXCERPT_MAGIC {
        return Err(format!("{excerpt_path}: not a stream excerpt"));
    }
    if word(8) != EXCERPT_VERSION {
        return Err(format!("{excerpt_path}: version {}", word(8)));
    }
    if long(24) != bundle_key(bundle) {
        return Err(format!(
            "{excerpt_path}: cut against another install's bundle"
        ));
    }
    let count = word(12) as usize;
    let mut table = vec![0u8; count * 16];
    file.read_exact(&mut table)
        .map_err(|e| format!("{excerpt_path}: {e}"))?;
    let mut ranges = Vec::with_capacity(count);
    let mut at = EXCERPT_HEAD + table.len() as u64;
    for entry in table.chunks_exact(16) {
        let offset = u64::from_le_bytes(entry[0..8].try_into().unwrap());
        let bytes = u64::from_le_bytes(entry[8..16].try_into().unwrap());
        ranges.push((offset, bytes, at));
        at += bytes;
    }
    let length = file.metadata().map_err(|e| e.to_string())?.len();
    if length != at || ranges.windows(2).any(|w| w[0].0 + w[0].1 > w[1].0) {
        return Err(format!("{excerpt_path}: its table does not match its size"));
    }
    let info = ExcerptInfo {
        ranges: ranges.len(),
        bytes: at - EXCERPT_HEAD - table.len() as u64,
        stream_len: long(16),
    };
    let excerpt = Arc::new(Excerpt {
        path: excerpt_path.to_string(),
        stream: stream_path.to_string(),
        stream_len: long(16),
        ranges,
    });
    let mut excerpts = EXCERPTS
        .lock()
        .map_err(|_| "excerpts poisoned".to_string())?;
    excerpts.retain(|other| !same_file(&other.stream, stream_path));
    excerpts.push(excerpt);
    Ok(info)
}

/// The stream at `stream_path`, or its attached excerpt when the file is
/// absent.
pub fn open(stream_path: &str) -> Result<Box<dyn Source>, String> {
    match File::open(stream_path) {
        Ok(file) => {
            let noted = RECORDING.with(|recording| {
                recording
                    .borrow()
                    .as_ref()
                    .is_some_and(|(name, _)| same_file(name, stream_path))
            });
            Ok(if noted {
                Box::new(Noted { file, at: 0 })
            } else {
                Box::new(file)
            })
        }
        Err(error) => match excerpt_for(stream_path) {
            Some(excerpt) => {
                let file = File::open(&excerpt.path)
                    .map_err(|e| format!("open {}: {}", excerpt.path, e))?;
                Ok(Box::new(ExcerptReader {
                    file,
                    excerpt,
                    at: 0,
                }))
            }
            None => Err(format!("open {}: {}", stream_path, error)),
        },
    }
}

/// The stream's length: the file's, or the one its excerpt records.
pub fn stream_len(stream_path: &str) -> Option<u64> {
    std::fs::metadata(stream_path)
        .map(|meta| meta.len())
        .ok()
        .or_else(|| excerpt_for(stream_path).map(|excerpt| excerpt.stream_len))
}

struct ExcerptReader {
    file: File,
    excerpt: Arc<Excerpt>,
    at: u64,
}

impl Read for ExcerptReader {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if buf.is_empty() || self.at >= self.excerpt.stream_len {
            return Ok(0);
        }
        let ranges = &self.excerpt.ranges;
        let next = ranges.partition_point(|range| range.0 <= self.at);
        let held = next
            .checked_sub(1)
            .map(|i| ranges[i])
            .filter(|&(start, bytes, _)| self.at < start + bytes);
        let Some((start, bytes, offset)) = held else {
            return Err(std::io::Error::other(format!(
                "0x{:08X} of {} is not in {}",
                self.at,
                file_name(&self.excerpt.stream),
                file_name(&self.excerpt.path)
            )));
        };
        let wanted = (buf.len() as u64).min(start + bytes - self.at) as usize;
        self.file
            .seek(SeekFrom::Start(offset + (self.at - start)))?;
        let got = self.file.read(&mut buf[..wanted])?;
        self.at += got as u64;
        Ok(got)
    }
}

impl Seek for ExcerptReader {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        let at = match to {
            SeekFrom::Start(at) => Some(at),
            SeekFrom::Current(by) => self.at.checked_add_signed(by),
            SeekFrom::End(by) => self.excerpt.stream_len.checked_add_signed(by),
        };
        self.at = at.ok_or_else(|| std::io::Error::other("seek before the stream's start"))?;
        Ok(self.at)
    }
}

thread_local! {
    /// The stream whose reads are being noted on this thread, and the
    /// `(offset, bytes)` read so far ([`note_reads`]).
    static RECORDING: RefCell<Option<(String, Vec<(u64, u64)>)>> = const { RefCell::new(None) };
}

/// The original stream with every read noted.
struct Noted {
    file: File,
    at: u64,
}

impl Read for Noted {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let got = self.file.read(buf)?;
        if got > 0 {
            RECORDING.with(|recording| {
                if let Some((_, reads)) = recording.borrow_mut().as_mut() {
                    reads.push((self.at, got as u64));
                }
            });
        }
        self.at += got as u64;
        Ok(got)
    }
}

impl Seek for Noted {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        self.at = self.file.seek(to)?;
        Ok(self.at)
    }
}

/// `run`, with every read this thread makes of `stream_path` noted: the
/// ranges read, sorted and merged.
pub fn note_reads<T>(stream_path: &str, run: impl FnOnce() -> T) -> (T, Vec<(u64, u64)>) {
    RECORDING
        .with(|recording| *recording.borrow_mut() = Some((stream_path.to_string(), Vec::new())));
    let out = run();
    let mut reads = RECORDING
        .with(|recording| recording.borrow_mut().take())
        .map(|(_, reads)| reads)
        .unwrap_or_default();
    reads.sort_unstable();
    let mut merged: Vec<(u64, u64)> = Vec::with_capacity(reads.len());
    for (offset, bytes) in reads {
        match merged.last_mut() {
            Some(last) if offset <= last.0 + last.1 => {
                last.1 = last.1.max(offset + bytes - last.0);
            }
            _ => merged.push((offset, bytes)),
        }
    }
    (out, merged)
}

/// Writes the excerpt of `stream_path` holding `ranges` (as [`note_reads`]
/// gives them) to `out`, keyed by the region's bundle ([`bundle_key`]).
/// Returns the bytes of stream it holds.
pub fn write_excerpt(
    stream_path: &str,
    ranges: &[(u64, u64)],
    bundle_key: u64,
    out: &std::path::Path,
) -> Result<u64, String> {
    let fail = |e: std::io::Error| format!("{}: {e}", out.display());
    let mut stream = File::open(stream_path).map_err(|e| format!("open {stream_path}: {e}"))?;
    let stream_len = stream.metadata().map_err(|e| e.to_string())?.len();
    let partial = out.with_extension("vsx.partial");
    let mut file = std::io::BufWriter::new(File::create(&partial).map_err(fail)?);
    let mut head = Vec::with_capacity(EXCERPT_HEAD as usize + ranges.len() * 16);
    head.extend_from_slice(&EXCERPT_MAGIC);
    head.extend_from_slice(&EXCERPT_VERSION.to_le_bytes());
    head.extend_from_slice(&(ranges.len() as u32).to_le_bytes());
    head.extend_from_slice(&stream_len.to_le_bytes());
    head.extend_from_slice(&bundle_key.to_le_bytes());
    for &(offset, bytes) in ranges {
        head.extend_from_slice(&offset.to_le_bytes());
        head.extend_from_slice(&bytes.to_le_bytes());
    }
    file.write_all(&head).map_err(fail)?;
    let mut held = 0u64;
    let mut buffer = Vec::new();
    for &(offset, bytes) in ranges {
        stream
            .seek(SeekFrom::Start(offset))
            .map_err(|e| format!("{stream_path}: {e}"))?;
        buffer.resize(bytes as usize, 0);
        stream
            .read_exact(&mut buffer)
            .map_err(|e| format!("{stream_path} at 0x{offset:08X}: {e}"))?;
        file.write_all(&buffer).map_err(fail)?;
        held += bytes;
    }
    file.flush().map_err(fail)?;
    drop(file);
    std::fs::rename(&partial, out).map_err(fail)?;
    Ok(held)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::track_region;
    use crate::track_streamer::{parse_track_streamer, TrackStreamer};
    use crate::vita_residency::VitaResidencyIndex;
    use crate::vita_supplements::VitaSupplementIndex;

    /// What the device's region load reads of a stream (`main.rs`): the two
    /// indices, Y0, the auxiliary banks, the records beside Y0 and the
    /// dyno's roller. `device` builds the supplements as the device does
    /// (`build_past`), else as the cook does (`build`).
    fn load(
        region: &track_region::Region,
        directory: &TrackStreamer,
        stream: &str,
        device: bool,
    ) -> Result<Vec<Vec<u8>>, String> {
        let residency = VitaResidencyIndex::build_range(directory, stream, region.primary.clone())?;
        let supplements = if device {
            VitaSupplementIndex::build_past(directory, stream, region.primary.clone())?
        } else {
            VitaSupplementIndex::build(directory, stream)?
        };
        let mut out = vec![crate::index_cache::encode(0, &residency, &supplements)];
        out.push(crate::region_cook::read_y0(directory, stream)?);
        out.extend(crate::region_cook::read_auxiliary_banks(directory, stream)?);
        for name in crate::texture_anim::records_beside_y0(region.name) {
            if let Some(record) = directory.find_name(name) {
                out.push(read_stream_record(stream, record)?);
            }
        }
        if region.name == "L4RG" {
            let roller = crate::dyno_rollers::read(stream)?;
            out.push(roller.rgba);
            out.push(vec![roller.triangles.len() as u8, roller.vertices as u8]);
        }
        // The scenery's wooshes, read while driving.
        for row in crate::scenery_woosh::rows(directory) {
            let list = crate::scenery_woosh::read(stream, row)?;
            out.push(vec![list.map_or(0, |list| list.spheres.len() as u8)]);
        }
        Ok(out)
    }

    /// Every held region's load reads the same from its excerpt, the stream
    /// absent, as from the stream; a read the excerpt does not hold is an
    /// error naming its offset.
    #[test]
    fn the_excerpt_stands_in_for_the_stream() {
        for region in track_region::HELD {
            let host = |path: &str| path.replace("ux0:data/nfsu2/", "../nfsu2/");
            let (bundle_path, stream) = (host(region.bundle), host(region.stream));
            let Ok(bundle) = std::fs::read(&bundle_path) else {
                return;
            };
            let directory = parse_track_streamer(&bundle).expect("directory");
            let (original, ranges) =
                note_reads(&stream, || load(region, &directory, &stream, false));
            let original = original.expect("the stream's load");
            // Per process: worktrees' test runs share the host's temp folder.
            let out = std::env::temp_dir().join(format!(
                "vsx-test-{}-{}.vsx",
                region.name,
                std::process::id()
            ));
            let held = write_excerpt(&stream, &ranges, bundle_key(&bundle), &out).expect("write");
            let absent = format!("../nfsu2/TRACKS/absent/STREAM{}.BUN", region.name);
            let info = attach_excerpt(&absent, out.to_str().unwrap(), &bundle).expect("attach");
            eprintln!(
                "{}: {} ranges, {} KiB of {} KiB",
                region.name,
                info.ranges,
                held / 1024,
                info.stream_len / 1024
            );
            assert_eq!(info.bytes, held);
            assert_eq!(stream_len(&absent), Some(info.stream_len));
            let excerpted = load(region, &directory, &absent, true).expect("the excerpt's load");
            assert!(
                original == excerpted,
                "{}: the excerpt reads otherwise",
                region.name
            );
            // A primary past what the excerpt holds: the wooshes' tails take
            // a short record whole (Region C's first).
            let whole = region
                .primary
                .clone()
                .filter_map(|record| directory.record(record))
                .find(|record| {
                    let start = u64::from(record.stream_offset);
                    let end = start + u64::from(record.stream_span);
                    !ranges
                        .iter()
                        .any(|&(at, bytes)| at <= start && end <= at + bytes)
                })
                .expect("a primary not held");
            let missed = read_stream_record(&absent, whole).expect_err("a record not held");
            assert!(missed.contains("is not in"), "{missed}");
            assert!(attach_excerpt(&absent, out.to_str().unwrap(), b"another").is_err());
            let _ = std::fs::remove_file(&out);
        }
    }
}
