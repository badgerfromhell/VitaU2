//! A region's two boot indices kept in a file on the card (ours,
//! `tools/research-race-load/REPORT.md` 4.2b): the residency index
//! (`vita_residency`) and the supplement index (`vita_supplements`), which
//! every start built again from the region's stream, about 9 s of a Bayview
//! boot at 333 MHz. The device writes the file the first time a build boots
//! into a region and reads it at every start after; nothing is cooked.
//!
//! The file is read only under its key: this format's [`VERSION`], the
//! build's label, the region's primary records, the stream's length and the
//! directory's records (name, section, offset and span). A new build writes
//! its own file again, so a change to how either index is built never meets
//! an older build's file; a key that does not match, a short or unreadable
//! file, is built from the stream as before and written over.
//!
//! The residency index is kept as it is built, before `region_scenes` moves
//! a footprint (the boot applies those after either path).

use crate::track_streamer::TrackStreamer;
use crate::vita_residency::{Reader, VitaResidencyIndex, Writer};
use crate::vita_supplements::VitaSupplementIndex;

/// Where the files are kept, one a region.
pub const DIRECTORY: &str = concat!(env!("NFSU2_DATA_ROOT"), "/indices");
const MAGIC: [u8; 4] = *b"NIDX";
/// This format's version: bump it with any change to what is written.
pub const VERSION: u32 = 1;

/// The file of a region named `name` (`L4RA`).
pub fn path(name: &str) -> String {
    format!("{DIRECTORY}/{name}.bin")
}

/// The key a file is read under (the module's doc).
pub fn key(
    build: &str,
    directory: &TrackStreamer,
    stream_len: u64,
    primary: std::ops::RangeInclusive<usize>,
) -> u32 {
    let mut crc = crate::crc32::Crc32::new();
    crc.update(&VERSION.to_le_bytes());
    crc.update(build.as_bytes());
    crc.update(&(*primary.start() as u64).to_le_bytes());
    crc.update(&(*primary.end() as u64).to_le_bytes());
    crc.update(&stream_len.to_le_bytes());
    for record in directory.payload_records() {
        crc.update(&(record.index as u64).to_le_bytes());
        crc.update(record.name.as_bytes());
        crc.update(&[0]);
        crc.update(&record.section_number.to_le_bytes());
        crc.update(&record.stream_offset.to_le_bytes());
        crc.update(&record.stream_span.to_le_bytes());
    }
    crc.finish()
}

/// The indices as the file keeps them.
pub fn encode(
    key: u32,
    residency: &VitaResidencyIndex,
    supplements: &VitaSupplementIndex,
) -> Vec<u8> {
    let mut out = Writer::default();
    out.bytes(&MAGIC);
    out.u32(VERSION);
    out.u32(key);
    residency.write_to(&mut out);
    supplements.write_to(&mut out);
    let crc = crate::crc32::checksum(&out.0);
    out.u32(crc);
    out.0
}

/// The indices out of a file's `bytes`, none unless it is whole and its key
/// is `key`.
pub fn decode(bytes: &[u8], key: u32) -> Option<(VitaResidencyIndex, VitaSupplementIndex)> {
    let (body, tail) = bytes.split_at(bytes.len().checked_sub(4)?);
    if crate::crc32::checksum(body).to_le_bytes() != tail {
        return None;
    }
    let mut r = Reader::new(body);
    if r.take(4)? != MAGIC || r.u32()? != VERSION || r.u32()? != key {
        return None;
    }
    let residency = VitaResidencyIndex::read_from(&mut r)?;
    let supplements = VitaSupplementIndex::read_from(&mut r)?;
    r.is_done().then_some((residency, supplements))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Both indices read back from their file as built, for Bayview and
    /// Region G; another key, a cut file or a flipped byte reads nothing.
    #[test]
    fn the_indices_read_back_from_their_file_as_built() {
        for (bundle, stream, primary) in [
            (
                "../nfsu2/TRACKS/L4RA.BUN",
                "../nfsu2/TRACKS/STREAML4RA.BUN",
                26..=280,
            ),
            (
                "../nfsu2/TRACKS/L4RG.BUN",
                "../nfsu2/TRACKS/STREAML4RG.BUN",
                6..=31,
            ),
        ] {
            let Ok(bytes) = std::fs::read(bundle) else {
                continue;
            };
            let directory = crate::track_streamer::parse_track_streamer(&bytes).expect("directory");
            let stream_len = std::fs::metadata(stream).expect("stream").len();
            let residency = VitaResidencyIndex::build_range(&directory, stream, primary.clone())
                .expect("residency");
            let supplements = VitaSupplementIndex::build_past(&directory, stream, primary.clone())
                .expect("supplements");
            let key = key("test", &directory, stream_len, primary.clone());
            let file = encode(key, &residency, &supplements);
            let (r, s) = decode(&file, key).expect("decoded");
            assert_eq!(format!("{r:?}"), format!("{residency:?}"), "{bundle}");
            assert_eq!(format!("{s:?}"), format!("{supplements:?}"), "{bundle}");
            assert!(decode(&file, key ^ 1).is_none());
            assert!(decode(&file[..file.len() - 1], key).is_none());
            let mut flipped = file.clone();
            flipped[file.len() / 2] ^= 0x40;
            assert!(decode(&flipped, key).is_none());
            assert_ne!(
                key,
                super::key("other", &directory, stream_len, primary.clone())
            );
            assert_ne!(key, super::key("test", &directory, stream_len + 1, primary));
            eprintln!(
                "{bundle}: {} sections, {} supplements, {} KiB",
                residency.len(),
                supplements.len(),
                file.len() / 1024
            );
        }
    }
}
