//! A `GEOMETRY.BIN` read a piece at a time (ours, item 193).
//!
//! A car's geometry is 3.4 to 8.5 MB, and what reads it (`gizmo_nfs`'s
//! parts, `car_markers`, `car_hull`) wants a file whole in memory. The
//! readers never look across two solids, though: the file is one container
//! (`0x80134000`) of some six hundred solids (`0x80134010`, 161 KB at the
//! most) and, on a car, one of hulls (`0x80034020`) after it. So
//! [`for_each`] hands the file over in pieces of [`PIECE`] bytes, each a
//! well-formed file of its own: the container's header over as many whole
//! solids as fit. The block it is read into was 9 MiB, kept for the session
//! so that no car's load asked the heap for one; it is one MiB now.
//!
//! A piece keeps each chunk at its place in the file modulo [`ALIGN`], as the
//! hulls' payloads are found by their address (`0x5A1750`: aligned down to
//! 16 bytes), with a padding chunk (id 0, which every reader skips) before
//! the first.
//!
//! Usage: `geometry_pieces::for_each(path, &mut block, |piece| ...)?;`

use std::fs::File;
use std::io::{Error, ErrorKind, Read, Result};

/// How much of the file is in memory at once, unless one chunk is larger.
pub const PIECE: usize = 1 << 20;
/// A chunk's address in the file and in its piece agree modulo this.
const ALIGN: usize = 128;
/// A piece's container header and the padding chunk's, before its chunks.
const HEAD: usize = 16;
/// The container a geometry file's solids are in.
const SOLIDS: u32 = 0x8013_4000;

fn word(bytes: &[u8], at: usize) -> Option<u32> {
    let bytes = bytes.get(at..at + 4)?;
    Some(u32::from_le_bytes(bytes.try_into().ok()?))
}

/// The file from `at`, in the piece's block: `held` bytes of it so far.
struct Window<'a> {
    file: File,
    length: usize,
    block: &'a mut Vec<u8>,
    /// The file offset of the block's first chunk byte, and how many bytes
    /// of the file are in the block from it.
    at: usize,
    held: usize,
}

/// Where the chunks start in a block whose first is at `at` in the file.
fn first(at: usize) -> usize {
    HEAD + (at.wrapping_sub(HEAD)) % ALIGN
}

/// The block at least `bytes` long, asking the heap for no more than that.
fn room(block: &mut Vec<u8>, bytes: usize) -> Result<()> {
    if let Some(more) = bytes.checked_sub(block.len()) {
        block
            .try_reserve_exact(more)
            .map_err(|_| Error::new(ErrorKind::OutOfMemory, "out of memory"))?;
        block.resize(bytes, 0);
    }
    Ok(())
}

impl Window<'_> {
    /// The bytes held, from the first chunk's.
    fn bytes(&self) -> &[u8] {
        let from = first(self.at);
        &self.block[from..from + self.held]
    }

    /// Moves on to `at` (inside what is held or past it) and fills the block
    /// to `wanted` bytes from there, or to `end`.
    fn fill(&mut self, at: usize, wanted: usize, end: usize) -> Result<()> {
        let from = first(self.at);
        let keep = (self.at + self.held).saturating_sub(at);
        let size = wanted.min(end - at).max(keep);
        let to = first(at);
        room(self.block, to + size)?;
        if keep > 0 {
            let skipped = from + (at - self.at);
            self.block.copy_within(skipped..skipped + keep, to);
        } else if at > self.at + self.held {
            use std::io::{Seek, SeekFrom};
            self.file.seek(SeekFrom::Start(at as u64))?;
        }
        if size > keep {
            self.file
                .read_exact(&mut self.block[to + keep..to + size])?;
        }
        self.at = at;
        self.held = size;
        Ok(())
    }
}

/// `path` in pieces, in file order, each given to `take`: a run of solids
/// under their container's header, and any other chunk of the file's with a
/// payload by itself. `block` is what they are read into, grown to a little
/// over [`PIECE`] once. An error from `take` ends it.
pub fn for_each(
    path: impl AsRef<std::path::Path>,
    block: &mut Vec<u8>,
    mut take: impl FnMut(&[u8]) -> Result<()>,
) -> Result<()> {
    let file = File::open(path)?;
    let length = usize::try_from(file.metadata()?.len()).unwrap_or(usize::MAX);
    // The whole of it at once, so no piece grows the block again.
    room(block, PIECE + HEAD + ALIGN)?;
    let mut window = Window {
        file,
        length,
        block,
        at: 0,
        held: 0,
    };
    let mut at = 0;
    while at + 8 <= window.length {
        window.fill(at, PIECE, length)?;
        let (Some(id), Some(size)) = (word(window.bytes(), 0), word(window.bytes(), 4)) else {
            break;
        };
        let end = at.saturating_add(8).saturating_add(size as usize);
        if end > length {
            // As the readers of a whole file: what overruns it is not read.
            break;
        }
        if id == SOLIDS {
            solids(&mut window, at + 8, end, &mut take)?;
        } else if id != 0 {
            window.fill(at, end - at, length)?;
            give(&mut window, None, end - at, &mut take)?;
        }
        at = end;
    }
    Ok(())
}

/// The container's chunks from `at` to `end`, as many whole ones a piece as
/// fit.
fn solids(
    window: &mut Window<'_>,
    mut at: usize,
    end: usize,
    take: &mut impl FnMut(&[u8]) -> Result<()>,
) -> Result<()> {
    while at + 8 <= end {
        window.fill(at, PIECE, end)?;
        // What is held may run on past the container.
        let held = window.held.min(end - at);
        let mut whole = 0;
        while let Some(size) = word(window.bytes(), whole + 4) {
            let next = whole.saturating_add(8).saturating_add(size as usize);
            if next > held {
                break;
            }
            whole = next;
        }
        if whole == 0 {
            // One chunk larger than a piece: alone, whole.
            let size = word(window.bytes(), 4).unwrap_or(0) as usize;
            whole = size.saturating_add(8);
            if whole > end - at {
                // It overruns its container: the readers stop at it.
                return Ok(());
            }
            window.fill(at, whole, end)?;
        }
        give(window, Some(SOLIDS), whole, take)?;
        at += whole;
    }
    Ok(())
}

/// The first `bytes` held as a piece: in a container `id`'s header if one is
/// named, and padding up to the first chunk's place.
fn give(
    window: &mut Window<'_>,
    id: Option<u32>,
    bytes: usize,
    take: &mut impl FnMut(&[u8]) -> Result<()>,
) -> Result<()> {
    let from = first(window.at);
    let mut put = |at: usize, value: u32| {
        window.block[at..at + 4].copy_from_slice(&value.to_le_bytes());
    };
    // The padding chunk fills what is between the headers and the chunks.
    let pad = match id {
        Some(id) => {
            put(0, id);
            put(4, (from + bytes - 8) as u32);
            8
        }
        None => 0,
    };
    put(pad, 0);
    put(pad + 4, (from - pad - 8) as u32);
    take(&window.block[..from + bytes])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every geometry file of the game read in pieces: the readers' answers
    /// over the pieces, one after the other, are theirs over the whole file,
    /// and no piece is much over a MiB.
    #[test]
    fn the_pieces_read_as_the_file_does() {
        let Ok(cars) = std::fs::read_dir("../nfsu2/CARS") else {
            return;
        };
        let mut block = Vec::new();
        let (mut files, mut most, mut solids) = (0, 0, 0);
        let mut paths = Vec::new();
        for entry in cars.flatten() {
            paths.push(entry.path().join("GEOMETRY.BIN"));
        }
        if let Ok(rims) = std::fs::read_dir("../nfsu2/CARS/WHEELS") {
            paths.extend(rims.flatten().map(|entry| entry.path()).filter(|path| {
                path.file_name()
                    .is_some_and(|name| name.to_string_lossy().starts_with("GEOMETRY_"))
            }));
        }
        for path in paths {
            let Ok(whole) = std::fs::read(&path) else {
                continue;
            };
            let (mut parts, mut headers, mut markers, mut hulls, mut runs) =
                (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
            for_each(&path, &mut block, |piece| {
                most = most.max(piece.len());
                parts.extend(gizmo_nfs::parse_geometry(piece).expect("a piece parses"));
                headers.extend(crate::car_markers::solid_headers(piece));
                markers.extend(crate::car_markers::parse_markers(piece));
                hulls.extend(crate::car_hull::read_hulls(piece));
                runs.extend(crate::car_markers::run_flags(piece));
                Ok(())
            })
            .expect("the file reads");
            let name = path.display();
            let expected = gizmo_nfs::parse_geometry(&whole).expect("the file parses");
            assert_eq!(parts.len(), expected.len(), "{name}");
            for (part, expected) in parts.iter().zip(&expected) {
                assert_eq!(format!("{part:?}"), format!("{expected:?}"), "{name}");
            }
            assert_eq!(headers, crate::car_markers::solid_headers(&whole), "{name}");
            assert_eq!(
                format!("{markers:?}"),
                format!("{:?}", crate::car_markers::parse_markers(&whole)),
                "{name}"
            );
            assert_eq!(hulls, crate::car_hull::read_hulls(&whole), "{name}");
            assert_eq!(runs, crate::car_markers::run_flags(&whole), "{name}");
            files += 1;
            solids += headers.len();
        }
        println!("{files} files, {solids} solids, the largest piece {most} bytes");
        assert!(files == 0 || most <= PIECE + HEAD + ALIGN, "{most}");
    }

    /// A chunk larger than a piece comes whole and alone; one that overruns
    /// its container ends it, as in the readers.
    #[test]
    fn a_large_chunk_comes_whole() {
        let chunk = |id: u32, payload: &[u8]| {
            let mut out = id.to_le_bytes().to_vec();
            out.extend((payload.len() as u32).to_le_bytes());
            out.extend(payload);
            out
        };
        let mut inside = chunk(0x8013_4010, &[1; 40]);
        inside.extend(chunk(0x8013_4010, &vec![2; PIECE + 1000]));
        inside.extend(chunk(0x8013_4010, &[3; 24]));
        let mut file = chunk(SOLIDS, &inside);
        file.extend(chunk(0, &[0; 12]));
        file.extend(chunk(0x8003_4020, &[4; 100]));
        let path = std::env::temp_dir().join(format!("nfsu2-pieces-{}", std::process::id()));
        std::fs::write(&path, &file).unwrap();
        let mut pieces = Vec::new();
        for_each(&path, &mut Vec::new(), |piece| {
            pieces.push(piece.to_vec());
            Ok(())
        })
        .unwrap();
        let _ = std::fs::remove_file(&path);
        let payload = |piece: &[u8]| piece[piece.len() - 8..].to_vec();
        assert_eq!(pieces.len(), 4);
        assert_eq!(payload(&pieces[0]), [1; 8]);
        assert_eq!(payload(&pieces[1]), [2; 8]);
        assert!(pieces[1].len() > PIECE + 1000);
        assert_eq!(payload(&pieces[2]), [3; 8]);
        assert_eq!(payload(&pieces[3]), [4; 8]);
        assert_eq!(word(&pieces[3], 0), Some(0), "padding first, no container");
    }
}
