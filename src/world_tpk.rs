use std::error::Error;
use std::fmt;

const CHUNK_TPK: u32 = 0xB330_0000;
const CHUNK_DIRECTORY: u32 = 0xB331_0000;
const CHUNK_DATA: u32 = 0xB332_0000;

const CHUNK_HASHES: u32 = 0x3331_0002;
const CHUNK_INFO: u32 = 0x3331_0004;
const CHUNK_PLATFORM: u32 = 0x3331_0005;
const CHUNK_PIXELS: u32 = 0x3332_0002;

const HASH_STRIDE: usize = 0x08;
const INFO_STRIDE: usize = 0x7C;
const PLATFORM_STRIDE: usize = 0x20;

#[derive(Debug)]
pub struct WorldTpkError(String);

impl fmt::Display for WorldTpkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Error for WorldTpkError {}

type Result<T> = std::result::Result<T, WorldTpkError>;

fn err(message: impl Into<String>) -> WorldTpkError {
    WorldTpkError(message.into())
}

#[derive(Debug, Clone, Copy)]
struct Chunk {
    id: u32,
    payload: usize,
    size: usize,
}

impl Chunk {
    fn end(self) -> usize {
        self.payload + self.size
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WorldTexFormat {
    P8,
    Dxt1,
    Dxt3,
    Dxt5,
    Unknown(u32),
}

impl WorldTexFormat {
    pub fn from_raw(raw: u32) -> Self {
        match raw {
            0x0000_0029 => Self::P8,
            0x3154_5844 => Self::Dxt1,
            0x3354_5844 => Self::Dxt3,
            0x3554_5844 => Self::Dxt5,
            x => Self::Unknown(x),
        }
    }

    pub fn name(self) -> String {
        match self {
            Self::P8 => "P8".into(),
            Self::Dxt1 => "DXT1".into(),
            Self::Dxt3 => "DXT3".into(),
            Self::Dxt5 => "DXT5".into(),
            Self::Unknown(x) => {
                format!("0x{x:08X}")
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct WorldTextureEntry {
    pub index: usize,

    pub hash: u32,
    pub name: String,

    pub width: u16,
    pub height: u16,

    pub format: WorldTexFormat,

    pub image_placement: u32,
    pub palette_placement: u32,

    pub image_chain_size: u32,
    pub palette_size: u32,
    pub top_mip_size: u32,

    /// The pixel pool this entry's placements are relative to.
    ///
    /// Carried per entry rather than per TPK because a stream record holds
    /// more than one `B3300000` container and each has its own pool.
    pub pixel_payload_offset: usize,
    pub pixel_payload_size: usize,

    /// `+0x56` of the info record: how the texture blends. 2 on
    /// `HEADLIGHTGLOW`, the shop icons and `XE_RINGWAVEA`, which the
    /// original draws adding; 1 on `SFX_SMOKE_A_CS`, drawn over.
    pub blend: u8,

    /// `+0x55`: 1 turns on the alpha test at 95/255 (`0x5BCC30`).
    pub alpha_test: u8,

    /// `+0x51`, signed, and `+0x54`: where in the frame the original draws
    /// the texture's faces. `0x5CEB30` queues them under the layer, in the
    /// second of two arrays while `+0x54` is set, and `0x5CF420` draws the
    /// first array's layers upward, then the second's.
    pub layer: i8,
    pub late: bool,

    /// `+0x52`: how the texture's UVs scroll, 0 not at all
    /// (`texture_scroll`, item 59).
    pub scroll_kind: u8,
    /// `+0x58` to `+0x60`: the scroll's step, its two speeds and its two
    /// static offsets.
    pub scroll: [i16; 5],
}

#[derive(Debug)]
pub struct WorldTpk {
    pub entries: Vec<WorldTextureEntry>,

    pub pixel_payload_offset: usize,
    pub pixel_payload_size: usize,

    /// Entries dropped because their pixel range does not fit the pool.
    /// Reported rather than fatal; see the rejection check in the parser.
    pub rejected: Vec<(u32, String)>,

    /// How many B3300000 containers were merged into this directory.
    pub containers: usize,
}

impl WorldTpk {
    pub fn entry(&self, hash: u32) -> Option<&WorldTextureEntry> {
        self.entries.iter().find(|e| e.hash == hash)
    }
}

fn need(data: &[u8], offset: usize, size: usize) -> Result<&[u8]> {
    data.get(offset..offset + size).ok_or_else(|| {
        err(format!(
            "read outside buffer: \
                 0x{offset:X}+0x{size:X}"
        ))
    })
}

fn u16le(data: &[u8], offset: usize) -> Result<u16> {
    let b = need(data, offset, 2)?;

    Ok(u16::from_le_bytes([b[0], b[1]]))
}

fn u32le(data: &[u8], offset: usize) -> Result<u32> {
    let b = need(data, offset, 4)?;

    Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn c_string(data: &[u8], offset: usize, size: usize) -> Result<String> {
    let b = need(data, offset, size)?;

    let end = b.iter().position(|&x| x == 0).unwrap_or(b.len());

    Ok(String::from_utf8_lossy(&b[..end]).into_owned())
}

fn chunks(data: &[u8], start: usize, size: usize) -> Result<Vec<Chunk>> {
    let end = start
        .checked_add(size)
        .ok_or_else(|| err("chunk range overflow"))?;

    if end > data.len() {
        return Err(err(format!(
            "range 0x{start:X}..0x{end:X} \
             exceeds buffer"
        )));
    }

    let mut out = Vec::new();
    let mut p = start;

    while p < end {
        if end - p < 8 {
            return Err(err(format!("trailing bytes at 0x{p:X}")));
        }

        let id = u32le(data, p)?;

        let size = u32le(data, p + 4)? as usize;

        let payload = p + 8;

        let chunk_end = payload
            .checked_add(size)
            .ok_or_else(|| err("chunk end overflow"))?;

        if chunk_end > end {
            return Err(err(format!(
                "chunk 0x{id:08X} \
                 at 0x{p:X} overruns parent"
            )));
        }

        out.push(Chunk { id, payload, size });

        p = chunk_end;
    }

    Ok(out)
}

fn child(data: &[u8], parent: Chunk, wanted: u32) -> Result<Chunk> {
    chunks(data, parent.payload, parent.size)?
        .into_iter()
        .find(|c| c.id == wanted)
        .ok_or_else(|| {
            err(format!(
                "0x{:08X} missing child \
             0x{wanted:08X}",
                parent.id
            ))
        })
}

/// Bytes of `0x1111` padding before a pixel pool's first real byte.
///
/// Fixed, not a run to be consumed. Measured across all 206 TPK containers in
/// `STREAML4RA.BUN` and the five in the global packs: every one pads by
/// exactly 120 bytes, and a fixed 120 fits every placement in every
/// container.
const PIXEL_POOL_PADDING: usize = 120;

/// Where a pixel pool's placements are measured from.
///
/// This used to consume `0x1111` words until one did not match, which is the
/// same answer in 205 of 206 containers and wrong in the one whose pixel data
/// happens to begin with `0x1111`. `InGameCommon.bun`'s first container is
/// that one: it skipped 122 bytes instead of 120, which shifted every texture
/// in the pack by two bytes. A two-byte shift in a block-compressed image is
/// not a subtle artifact — it is uniform colour noise, and that is exactly
/// how the light beams rendered once the pack finally loaded. It also put
/// `MARKER_GOLD`'s last 32 bytes past the end of the pool, which is what made
/// the container fail to parse at all.
fn pixel_data_start(data: &[u8], pixels: Chunk) -> Result<usize> {
    let start = pixels
        .payload
        .checked_add(PIXEL_POOL_PADDING)
        .ok_or_else(|| err("pixel pool offset overflow"))?;

    if start >= pixels.end() {
        return Err(err("world texture pixel pool is shorter than its padding"));
    }

    // The padding is what it claims to be, or this is a container shaped
    // differently from every one measured and the offsets cannot be trusted.
    let padding = need(data, pixels.payload, PIXEL_POOL_PADDING)?;

    if !padding.chunks_exact(2).all(|word| word == [0x11, 0x11]) {
        return Err(err("pixel pool padding is not 0x1111"));
    }

    Ok(start)
}

/// Parses every `B3300000` container in `data` into one texture directory.
///
/// A stream record holds more than one container — records 139, 143 and 168
/// each hold two — and reading only the first left the second's textures
/// unresolved. That is where the forklifts, cargo ships, container end caps,
/// crane spiders, foundry heaters and the shortcut tunnel's artwork live.
pub fn parse_world_tpk(data: &[u8]) -> Result<WorldTpk> {
    let roots = chunks(data, 0, data.len())?;

    let containers = roots
        .iter()
        .copied()
        .filter(|c| c.id == CHUNK_TPK)
        .collect::<Vec<_>>();

    if containers.is_empty() {
        return Err(err("missing B3300000 TPK"));
    }

    let mut merged: Option<WorldTpk> = None;

    for tpk in containers {
        let one = parse_one_container(data, tpk)?;
        match &mut merged {
            None => merged = Some(one),
            Some(all) => {
                // A hash repeated across containers keeps the first, matching
                // the "first wins" precedence the rest of the resolver uses.
                for entry in one.entries {
                    if all.entry(entry.hash).is_none() {
                        all.entries.push(entry);
                    }
                }
                all.rejected.extend(one.rejected);
                all.containers += 1;
            }
        }
    }

    Ok(merged.expect("at least one container"))
}

fn parse_one_container(data: &[u8], tpk: Chunk) -> Result<WorldTpk> {
    let directory = child(data, tpk, CHUNK_DIRECTORY)?;

    let data_container = child(data, tpk, CHUNK_DATA)?;

    let hashes = child(data, directory, CHUNK_HASHES)?;

    let infos = child(data, directory, CHUNK_INFO)?;

    let platforms = child(data, directory, CHUNK_PLATFORM)?;

    let pixels = child(data, data_container, CHUNK_PIXELS)?;

    if hashes.size % HASH_STRIDE != 0 {
        return Err(err("33310002 size not /8"));
    }

    if infos.size % INFO_STRIDE != 0 {
        return Err(err("33310004 size not /0x7C"));
    }

    if platforms.size % PLATFORM_STRIDE != 0 {
        return Err(err("33310005 size not /0x20"));
    }

    let hash_count = hashes.size / HASH_STRIDE;

    let info_count = infos.size / INFO_STRIDE;

    let platform_count = platforms.size / PLATFORM_STRIDE;

    // UG2 aligns the actual texture pool with leading
    // 0x1111 words. ImagePlacement and PalettePlacement
    // are relative to the first non-padding byte, not the
    // 0x33320002 chunk payload itself.
    let pixel_payload_offset = pixel_data_start(data, pixels)?;

    let pixel_payload_size = pixels.end() - pixel_payload_offset;

    if hash_count != info_count || hash_count != platform_count {
        return Err(err(format!(
            "parallel table counts disagree: \
             hash={hash_count} \
             info={info_count} \
             platform={platform_count}"
        )));
    }

    let mut entries = Vec::with_capacity(hash_count);
    let mut rejected = Vec::<(u32, String)>::new();

    for i in 0..hash_count {
        let hp = (hashes.payload + i * HASH_STRIDE);

        let ip = (infos.payload + i * INFO_STRIDE);

        let pp = (platforms.payload + i * PLATFORM_STRIDE);

        let hash = u32le(data, hp)?;

        let info_hash = u32le(data, ip + 0x24)?;

        if hash != info_hash {
            return Err(err(format!(
                "record {i}: hash table \
                 {hash:08X} != \
                 info {info_hash:08X}"
            )));
        }

        let name = c_string(data, ip + 0x0C, 0x18)?;

        let image_placement = u32le(data, ip + 0x30)?;

        let palette_placement = u32le(data, ip + 0x34)?;

        let image_chain_size = u32le(data, ip + 0x38)?;

        let palette_size = u32le(data, ip + 0x3C)?;

        let top_mip_size = u32le(data, ip + 0x40)?;

        let width = u16le(data, ip + 0x44)?;

        let height = u16le(data, ip + 0x46)?;

        let blend = need(data, ip + 0x56, 1)?[0];

        let alpha_test = need(data, ip + 0x55, 1)?[0];

        let layer = need(data, ip + 0x51, 1)?[0] as i8;

        let late = need(data, ip + 0x54, 1)?[0] != 0;

        let scroll_kind = need(data, ip + 0x52, 1)?[0];

        let scroll_bytes = need(data, ip + 0x58, 10)?;
        let scroll: [i16; 5] = std::array::from_fn(|index| {
            i16::from_le_bytes([scroll_bytes[2 * index], scroll_bytes[2 * index + 1]])
        });

        let raw_format = u32le(data, pp + 0x14)?;

        // A texture whose pixel range does not fit its pool is dropped, and
        // the rest of the pack is kept.
        //
        // This used to fail the whole TPK, and it is why the global packs
        // loaded since v29 have never resolved anything. `InGameCommon.bun`'s
        // first container holds 71 textures including SFX_LIGHT_BEAMA/B,
        // SFX_NEONBARB and SFX_SMOKE_B_CS, and exactly one of them - FF5C5546
        // - has a top mip that runs past the pool. One bad entry discarded
        // seventy good ones, silently, because the caller only had `.ok()`.
        //
        // Dropping the entry is safe in a way that failing the pack is not: a
        // material that binds it falls back to the missing-texture colour,
        // which is the behaviour it already had.
        let image_end = image_placement as usize + top_mip_size as usize;

        let image_chain_end = (image_placement as usize).checked_add(image_chain_size as usize);

        let palette_end = (palette_size != 0)
            .then(|| (palette_placement as usize).checked_add(palette_size as usize))
            .flatten();

        let rejection = if image_end > pixel_payload_size {
            Some("top mip exceeds pixel pool".to_string())
        } else if image_chain_end.is_none_or(|end| end > pixel_payload_size) {
            Some("image mip chain exceeds pixel pool".to_string())
        } else if palette_size != 0 && palette_end.is_none_or(|end| end > pixel_payload_size) {
            Some("palette exceeds pixel pool".to_string())
        } else {
            None
        };

        if let Some(reason) = rejection {
            rejected.push((hash, reason));
            continue;
        }

        entries.push(WorldTextureEntry {
            index: i,

            hash,
            name,

            width,
            height,

            format: WorldTexFormat::from_raw(raw_format),

            image_placement,
            palette_placement,

            image_chain_size,
            palette_size,
            top_mip_size,

            pixel_payload_offset,
            pixel_payload_size,

            blend,
            alpha_test,

            layer,
            late,

            scroll_kind,
            scroll,
        });
    }

    Ok(WorldTpk {
        entries,

        pixel_payload_offset,

        pixel_payload_size,

        rejected,

        containers: 1,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn padded_pool(trailing: &[u8]) -> Vec<u8> {
        let mut data = vec![0x11u8; PIXEL_POOL_PADDING];
        data.extend_from_slice(trailing);
        data
    }

    fn pool_chunk(data: &[u8]) -> Chunk {
        Chunk {
            id: CHUNK_PIXELS,
            payload: 0,
            size: data.len(),
        }
    }

    #[test]
    fn a_pixel_pool_starts_after_its_fixed_padding() {
        let data = padded_pool(&[0x34, 0x12]);
        assert_eq!(
            pixel_data_start(&data, pool_chunk(&data)).unwrap(),
            PIXEL_POOL_PADDING
        );
    }

    /// The case that broke `InGameCommon.bun`: pixel data whose first bytes
    /// are themselves `0x1111`. Consuming the run rather than the fixed pad
    /// skipped two bytes too many and turned every texture in the pack into
    /// colour noise.
    #[test]
    fn pixel_data_beginning_with_the_padding_word_is_not_skipped() {
        let data = padded_pool(&[0x11, 0x11, 0x34, 0x12]);
        assert_eq!(
            pixel_data_start(&data, pool_chunk(&data)).unwrap(),
            PIXEL_POOL_PADDING,
            "the pad is a fixed length, not a run to consume",
        );
    }

    #[test]
    fn a_pool_shorter_than_its_padding_is_rejected() {
        let data = vec![0x11u8; PIXEL_POOL_PADDING];
        assert!(pixel_data_start(&data, pool_chunk(&data)).is_err());
    }

    /// If the pad is not padding, this container is shaped differently from
    /// every one measured and its placements cannot be trusted.
    #[test]
    fn a_pool_whose_padding_is_not_padding_is_rejected() {
        let mut data = padded_pool(&[0x34, 0x12]);
        data[64] = 0x22;
        assert!(pixel_data_start(&data, pool_chunk(&data)).is_err());
    }
}
