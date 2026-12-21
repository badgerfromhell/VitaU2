//! The intros' files (item 157, research note O7): the chunk walk every `.bun`
//! shares, a scene bundle's header and its animation banks, and the loader
//! that reads them off the main thread.
//!
//! A `Scene_<name>_BundleB.bun` holds textures and solids for the skinned
//! actors (about a megabyte) around the three things the intro needs:
//!
//! - **`0x80037020`**, the scene container: **`0x37030`**, the header
//!   (`0x4377F0`) with the scene's hash, the context and the three frame
//!   counts, and **`0x37040`**, the actors' records (`nis_actors`);
//! - **`0x00E34010`**, the animation banks (ELF relocatable objects, as
//!   `world_anim` reads them), which hold the cars' and the actors' tracks;
//! - **`0x00E34009`**, the skeleton banks (the same ELF form, with
//!   `__Skeleton:::<name>` symbols), the actors'.
//!
//! The loader walks the top-level chunk headers with seeks and reads only
//! those chunks (the banks come to about 85 KB of 750), so a load costs a few
//! small reads.

use std::io::{Read, Seek, SeekFrom};
use std::sync::mpsc;

use crate::nis_actors::{bstring_hash, ActorRecord};
use crate::world_anim::Bank;

pub const CHUNK_SCENE: u32 = 0x8003_7020;
pub const CHUNK_HEADER: u32 = 0x0003_7030;
pub const CHUNK_ACTOR: u32 = 0x0003_7040;
pub const CHUNK_BANK: u32 = 0x00E3_4010;
pub const CHUNK_SKELETON: u32 = 0x00E3_4009;

pub fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

pub fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

pub fn f32_at(bytes: &[u8], at: usize) -> Option<f32> {
    u32_at(bytes, at).map(f32::from_bits)
}

/// Every chunk of `data` from `start` to `end`, a container's children
/// after it: `visit(id, offset, size, path)` with the containers above it.
pub fn walk(
    data: &[u8],
    start: usize,
    end: usize,
    path: &mut Vec<u32>,
    visit: &mut dyn FnMut(u32, usize, usize, &[u32]),
) {
    let mut at = start;
    while at + 8 <= end.min(data.len()) {
        let (Some(id), Some(size)) = (u32_at(data, at), u32_at(data, at + 4)) else {
            return;
        };
        let size = size as usize;
        if size > end.min(data.len()) - at - 8 {
            return;
        }
        visit(id, at, size, path);
        if id & 0x8000_0000 != 0 {
            path.push(id);
            walk(data, at + 8, at + 8 + size, path, visit);
            path.pop();
        }
        at += 8 + size;
    }
}

/// `0x4377F0`'s scene header (`0x37030`): the fields the intro reads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Header {
    /// `+0x00`: the scene's name hash, `bStringHash("IntroNis08")`.
    pub hash: u32,
    /// `+0x18`: the header context (0 in all 28 installed).
    pub context: i32,
    /// `+0x28`: the last frame, at which the scene is over.
    pub end_frame: i32,
    /// `+0x2C`: the frame the race's countdown ends on.
    pub countdown_frame: i32,
    /// `+0x30`: the frame the camera and the cars' tracks run to, from
    /// which the race counts down.
    pub start_frame: i32,
}

impl Header {
    /// The header record at `at` (the chunk's payload).
    pub fn parse(bytes: &[u8], at: usize) -> Option<Header> {
        let i = |offset: usize| u32_at(bytes, at + offset).map(|v| v as i32);
        Some(Header {
            hash: u32_at(bytes, at)?,
            context: i(0x18)?,
            end_frame: i(0x28)?,
            countdown_frame: i(0x2C)?,
            start_frame: i(0x30)?,
        })
    }
}

/// One scene bundle, as much as the intro reads.
pub struct SceneBundle {
    pub header: Header,
    /// Each animation bank's tracks by name, with the bank (for its nodes).
    pub banks: Vec<Bank>,
    /// The actors' records in resource order (`0x435FC0` walks them so).
    pub actors: Vec<ActorRecord>,
    /// The skeleton banks.
    pub skeletons: Vec<Bank>,
}

/// The top-level chunks of `path` with one of the ids `wanted`, in file order,
/// their payloads: the headers are walked with seeks and only these chunks
/// are read.
pub fn read_chunks(path: &str, wanted: &[u32]) -> Result<Vec<(u32, Vec<u8>)>, String> {
    Ok(read_chunks_placed(path, wanted)?
        .into_iter()
        .map(|(id, _, body)| (id, body))
        .collect())
}

/// [`read_chunks`] with each chunk's file offset (its header's), for a
/// payload whose children are aligned to the file's 16 bytes, not the
/// payload's (the solids, `nis_actor_mesh::solids_placed`).
pub fn read_chunks_placed(path: &str, wanted: &[u32]) -> Result<Vec<(u32, u64, Vec<u8>)>, String> {
    let mut file = std::fs::File::open(path).map_err(|e| format!("{path}: {e}"))?;
    let length = file
        .seek(SeekFrom::End(0))
        .map_err(|e| format!("{path}: {e}"))?;
    let mut out = Vec::new();
    let mut at = 0u64;
    while at + 8 <= length {
        let mut head = [0u8; 8];
        file.seek(SeekFrom::Start(at))
            .and_then(|_| file.read_exact(&mut head))
            .map_err(|e| format!("{path} at {at}: {e}"))?;
        let id = u32::from_le_bytes([head[0], head[1], head[2], head[3]]);
        let size = u64::from(u32::from_le_bytes([head[4], head[5], head[6], head[7]]));
        if at + 8 + size > length {
            break;
        }
        if wanted.contains(&id) {
            let mut body = vec![0u8; size as usize];
            file.read_exact(&mut body)
                .map_err(|e| format!("{path} at {at}: {e}"))?;
            out.push((id, at, body));
        }
        at += 8 + size;
    }
    Ok(out)
}

impl SceneBundle {
    /// Reads `path`'s scene header and animation banks with seeks.
    pub fn read(path: &str) -> Result<SceneBundle, String> {
        let mut header = None;
        let mut banks = Vec::new();
        let mut actors = Vec::new();
        let mut skeletons = Vec::new();
        for (id, body) in read_chunks(path, &[CHUNK_BANK, CHUNK_SCENE, CHUNK_SKELETON])? {
            if id == CHUNK_BANK {
                banks.push(Bank::read(&body)?);
            } else if id == CHUNK_SKELETON {
                skeletons.push(Bank::read(&body)?);
            } else {
                walk(
                    &body,
                    0,
                    body.len(),
                    &mut Vec::new(),
                    &mut |kind, offset, size, _| {
                        if kind == CHUNK_HEADER && header.is_none() {
                            header = Header::parse(&body, offset + 8);
                        } else if kind == CHUNK_ACTOR {
                            if let Some(record) =
                                ActorRecord::from_chunk(&body[offset + 8..offset + 8 + size])
                            {
                                actors.push(record);
                            }
                        }
                    },
                );
            }
        }
        Ok(SceneBundle {
            header: header.ok_or_else(|| format!("{path}: no scene header"))?,
            banks,
            actors,
            skeletons,
        })
    }

    /// The skeleton banks of any bundle (`GLOBALB.BUN`'s `ROOT`).
    pub fn skeleton_banks(path: &str) -> Result<Vec<Bank>, String> {
        read_chunks(path, &[CHUNK_SKELETON])?
            .into_iter()
            .map(|(_, body)| Bank::read(&body))
            .collect()
    }

    /// The track whose name hashes to `hash` (`0x434850`'s lookup) in any
    /// bank: its bank and node offset.
    pub fn track_by_hash(&self, hash: u32) -> Option<(&Bank, usize)> {
        self.banks.iter().find_map(|bank| {
            bank.anims()
                .ok()?
                .into_iter()
                .find(|(track, _)| bstring_hash(track) == hash)
                .map(|(_, at)| (bank, at))
        })
    }

    /// The track named `name` in any bank: its bank and node offset.
    pub fn track(&self, name: &str) -> Option<(&Bank, usize)> {
        self.banks.iter().find_map(|bank| {
            bank.anims()
                .ok()?
                .into_iter()
                .find(|(track, _)| track == name)
                .map(|(_, at)| (bank, at))
        })
    }
}

/// A background read of a file set: the thread reads, the frame polls.
pub struct Loader<T: Send + 'static> {
    receiver: mpsc::Receiver<Result<T, String>>,
    done: Option<Result<T, String>>,
}

impl<T: Send + 'static> Loader<T> {
    /// Runs `work` on its own thread (a small stack, as the runtime's other
    /// workers have). A thread that cannot be made is a failed load.
    pub fn spawn(work: impl FnOnce() -> Result<T, String> + Send + 'static) -> Loader<T> {
        let (sender, receiver) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("nis-intro".to_string())
            .stack_size(256 * 1024)
            .spawn(move || {
                let _ = sender.send(work());
            });
        Loader {
            receiver,
            done: spawned
                .err()
                .map(|error| Err(format!("the loader thread: {error}"))),
        }
    }

    /// The result once the thread has finished; `None` while it runs. The
    /// result stays for [`Loader::take`].
    pub fn poll(&mut self) -> Option<&Result<T, String>> {
        if self.done.is_none() {
            match self.receiver.try_recv() {
                Ok(result) => self.done = Some(result),
                Err(mpsc::TryRecvError::Empty) => return None,
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.done = Some(Err("the loader thread ended without a result".to_string()))
                }
            }
        }
        self.done.as_ref()
    }

    pub fn take(&mut self) -> Option<Result<T, String>> {
        self.poll();
        self.done.take()
    }
}

/// Where the host tests find the game's files.
#[cfg(test)]
pub fn game_file(relative: &str) -> Option<String> {
    ["../nfsu2"]
        .iter()
        .map(|root| format!("{root}/{relative}"))
        .find(|path| std::fs::metadata(path).is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_loader_hands_over_its_result() {
        let mut loader = Loader::spawn(|| Ok(7u32));
        let mut result = None;
        for _ in 0..1_000 {
            if loader.poll().is_some() {
                result = loader.take();
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert_eq!(result, Some(Ok(7)));
    }
}
