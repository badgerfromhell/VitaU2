//! The sky.
//!
//! `SPEED2.EXE` names five skies and morphs between them through
//! `fx\skymorph.efx`: `SKY_SUNRISE_A`, `SKY_NIGHT_A`, `SKY_SUNSET_A`,
//! `SKY_OVERCASTA` and `SKY_MOON_A`, each paired with a `_CAP`. `0x0060FD40`
//! resolves eight of them into a ring and `0x0060FAA0` walks it two at a time
//! (`0x8A1C94 + 2 & 7`) with a cross-fade. NFSU2 free roam is a night
//! game, so `SKY_NIGHT_A` plus `SKY_NIGHT_A_CAP` is the pair that matters.
//!
//! None of those names occur anywhere in the installed data, which is why
//! three builds assumed the sky was missing or unparsed. The data references
//! them by **hash**: EA's `bStringHash`, `h = h * 33 + c` seeded `0xFFFFFFFF`.
//! That reproduces all 186 material names in `GLOBALB.BUN` exactly, where the
//! file happens to carry each name and its hash side by side.
//!
//! They live in `TRACKS/LOC4DYNTEX.BIN`, which is an ordinary TPK. An earlier
//! note in this project called its `0x33310003` chunk an undecoded sky format.
//! It is neither undecoded nor a sky format; it is a 24-byte directory of
//! separately compressed blocks:
//!
//! | offset | meaning |
//! |---|---|
//! | `+0x00` | name hash |
//! | `+0x04` | absolute file offset of the block |
//! | `+0x08` | compressed size |
//! | `+0x0C` | decompressed size |
//! | `+0x10` | `0x100` on every record |
//! | `+0x14` | zero |
//!
//! Not every block uses the same codec: `SKY_NIGHT_A` and its cap are JDLZ,
//! `SKY_SUNRISE_A` and `SKY_SUNSET_A` are HUFF. `compression::decompress`
//! dispatches on the magic, so this does not have to care.
//!
//! What a block decompresses to is the pixel payload followed by a 156-byte
//! trailer, and the trailer is not a new format either: it is the standard
//! `0x7C` texture-info record this runtime already parses in `world_tpk`,
//! followed by the standard `0x20` platform record. Name at `+0x0C`, hash at
//! `+0x24`, width and height at `+0x44` and `+0x46`, then the mip count and
//! the four-character format code.

use gizmo_nfs::compression;

/// EA's `bStringHash`.
///
/// Verified against every named material in `GLOBALB.BUN` by
/// [`tests::the_hash_reproduces_every_material_name`], which fails if this
/// ever stops being the game's own function.
pub fn bstring_hash(name: &str) -> u32 {
    let mut hash: u32 = 0xFFFF_FFFF;
    for byte in name.as_bytes() {
        hash = hash.wrapping_mul(33).wrapping_add(*byte as u32);
    }
    hash
}

/// The night sky's two halves: the band around the horizon and the cap over
/// the top.
pub const NIGHT: &str = "SKY_NIGHT_A";
pub const NIGHT_CAP: &str = "SKY_NIGHT_A_CAP";

const CHUNK_TPK: u32 = 0xB330_0000;
const CHUNK_DIRECTORY: u32 = 0xB331_0000;
const CHUNK_BLOCKS: u32 = 0x3331_0003;

/// The directory record: hash, offset, packed size, unpacked size, then two
/// fields that read `0x100` and zero on all 58 entries.
const BLOCK_STRIDE: usize = 24;

/// The trailer after a block's pixels: a `0x7C` texture-info record and a
/// `0x20` platform record.
const INFO_STRIDE: usize = 0x7C;
const PLATFORM_STRIDE: usize = 0x20;
const TRAILER: usize = INFO_STRIDE + PLATFORM_STRIDE;

const INFO_NAME: usize = 0x0C;
const INFO_NAME_LEN: usize = 0x18;
const INFO_HASH: usize = 0x24;
const INFO_WIDTH: usize = 0x44;
const INFO_HEIGHT: usize = 0x46;
const PLATFORM_MIPS: usize = 0x10;
const PLATFORM_FORMAT: usize = 0x14;

fn u32_at(buf: &[u8], at: usize) -> Option<u32> {
    let bytes = buf.get(at..at + 4)?;
    Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn u16_at(buf: &[u8], at: usize) -> Option<u16> {
    let bytes = buf.get(at..at + 2)?;
    Some(u16::from_le_bytes([bytes[0], bytes[1]]))
}

/// One entry of the directory, before anything is decompressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SkyBlock {
    pub hash: u32,
    pub offset: usize,
    pub packed: usize,
    pub unpacked: usize,
}

/// A decoded sky texture, still in the block format the file ships.
#[derive(Clone, Debug)]
pub struct SkyTexture {
    pub name: String,
    pub hash: u32,
    pub width: u16,
    pub height: u16,
    pub mips: u32,
    /// `DXT1` for the band, `DXT3` for the cap.
    pub format: [u8; 4],
    /// The compressed-texture payload, with the trailer removed.
    pub pixels: Vec<u8>,
}

impl SkyTexture {
    pub fn format_name(&self) -> &str {
        core::str::from_utf8(&self.format).unwrap_or("?")
    }
}

/// The body span of the chunk at `at`, if it carries `want`.
fn chunk_body(data: &[u8], at: usize, want: u32) -> Option<(usize, usize)> {
    let id = u32_at(data, at)?;
    let size = u32_at(data, at + 4)? as usize;
    if id != want || at + 8 + size > data.len() {
        return None;
    }
    Some((at + 8, size))
}

/// Scans the chunks inside `span` for one carrying `want`.
fn find_chunk(data: &[u8], span: (usize, usize), want: u32) -> Option<(usize, usize)> {
    let (start, len) = span;
    let mut at = start;
    while at + 8 <= start + len {
        let id = u32_at(data, at)?;
        let size = u32_at(data, at + 4)? as usize;
        if size == 0 || at + 8 + size > start + len {
            return None;
        }
        if id == want {
            return Some((at + 8, size));
        }
        at += 8 + size;
    }
    None
}

/// Walks the container for the `0x33310003` directory and returns its blocks.
pub fn block_directory(data: &[u8]) -> Vec<SkyBlock> {
    let mut blocks = Vec::new();
    let Some(tpk) = chunk_body(data, 0, CHUNK_TPK) else {
        return blocks;
    };
    let Some(directory) = find_chunk(data, tpk, CHUNK_DIRECTORY) else {
        return blocks;
    };
    let Some((start, len)) = find_chunk(data, directory, CHUNK_BLOCKS) else {
        return blocks;
    };
    for record in (start..start + len).step_by(BLOCK_STRIDE) {
        if record + BLOCK_STRIDE > start + len {
            break;
        }
        let (Some(hash), Some(offset), Some(packed), Some(unpacked)) = (
            u32_at(data, record),
            u32_at(data, record + 4),
            u32_at(data, record + 8),
            u32_at(data, record + 12),
        ) else {
            break;
        };
        blocks.push(SkyBlock {
            hash,
            offset: offset as usize,
            packed: packed as usize,
            unpacked: unpacked as usize,
        });
    }
    blocks
}

/// Decodes one sky texture by name.
pub fn load(data: &[u8], name: &str) -> Option<SkyTexture> {
    let hash = bstring_hash(name);
    let block = block_directory(data).into_iter().find(|b| b.hash == hash)?;
    decode_block(data, block)
}

/// Decompresses a block and reads the texture record off its tail.
pub fn decode_block(data: &[u8], block: SkyBlock) -> Option<SkyTexture> {
    let packed = data.get(block.offset..block.offset + block.packed)?;
    let plain = compression::decompress(packed).ok()?;
    if plain.len() != block.unpacked || plain.len() <= TRAILER {
        return None;
    }
    let info = plain.len() - TRAILER;
    let platform = plain.len() - PLATFORM_STRIDE;

    let name_bytes = plain.get(info + INFO_NAME..info + INFO_NAME + INFO_NAME_LEN)?;
    let end = name_bytes.iter().position(|&c| c == 0).unwrap_or(0);
    let name = core::str::from_utf8(&name_bytes[..end]).ok()?.to_string();

    let mut format = [0u8; 4];
    format.copy_from_slice(plain.get(platform + PLATFORM_FORMAT..platform + PLATFORM_FORMAT + 4)?);

    Some(SkyTexture {
        hash: u32_at(&plain, info + INFO_HASH)?,
        width: u16_at(&plain, info + INFO_WIDTH)?,
        height: u16_at(&plain, info + INFO_HEIGHT)?,
        mips: u32_at(&plain, platform + PLATFORM_MIPS)?,
        format,
        pixels: plain[..info].to_vec(),
        name,
    })
}

/// Turns a decoded sky texture into the type the world texture pipeline
/// already uploads, so the sky goes up the same path as everything else
/// rather than getting an upload route of its own.
pub fn as_world_texture(
    sky: &SkyTexture,
) -> Option<crate::world_texture_decode::DecodedWorldTexture> {
    use crate::world_texture_decode::{CompressedWorldTexture, DecodedWorldTexture};
    use crate::world_tpk::WorldTexFormat;

    let format = match &sky.format {
        b"DXT1" => WorldTexFormat::Dxt1,
        b"DXT3" => WorldTexFormat::Dxt3,
        b"DXT5" => WorldTexFormat::Dxt5,
        _ => return None,
    };
    let (width, height) = (sky.width as usize, sky.height as usize);
    let block_bytes = if format == WorldTexFormat::Dxt1 {
        8
    } else {
        16
    };
    let top = width.div_ceil(4) * height.div_ceil(4) * block_bytes;

    // The CPU copy is the fallback the runtime falls back to when the direct
    // compressed upload is refused, so it has to exist even though the sky is
    // shipped compressed.
    let base = sky.pixels.get(..top)?;
    let rgba = match format {
        WorldTexFormat::Dxt1 => gizmo_nfs::texture::dxt::decode_dxt1(base, width, height),
        WorldTexFormat::Dxt3 => gizmo_nfs::texture::dxt::decode_dxt3(base, width, height),
        _ => gizmo_nfs::texture::dxt::decode_dxt5(base, width, height),
    };

    Some(DecodedWorldTexture {
        hash: sky.hash,
        name: sky.name.clone(),
        width: sky.width,
        height: sky.height,
        format,
        rgba,
        compressed: Some(CompressedWorldTexture {
            format,
            mip_levels: sky.mips,
            payload: sky.pixels.clone(),
        }),
        paletted: None,
        blend: 0,
        alpha_test: 0,
    })
}

/// How far out the dome sits. The backdrop projection's far plane is 24,000,
/// so this has room and is still far enough that parallax against the world
/// is invisible.
pub const DOME_RADIUS: f32 = 8_000.0;

/// Where the band hands over to the cap, in degrees above the horizon.
///
/// `SKY_NIGHT_A` is 512x128: four times as wide as it is tall, which is the
/// shape of a strip that wraps the horizon rather than a dome texture. The
/// cap is square, 256x256, and covers everything above this.
const BAND_TOP_DEGREES: f32 = 30.0;

/// Segments around the horizon. The band is one texture repeated once around,
/// so this only decides how round the horizon looks.
const DOME_SEGMENTS: usize = 32;
/// Rows within the band, to keep the texture from shearing across a tall
/// triangle.
const BAND_ROWS: usize = 3;
/// Rings within the cap.
const CAP_RINGS: usize = 4;

/// One dome vertex: a position in the dome's own space, and its texture
/// coordinate.
pub type DomeVertex = ([f32; 3], [f32; 2]);

fn ring_point(azimuth: f32, elevation: f32, radius: f32) -> [f32; 3] {
    let (sin_e, cos_e) = elevation.sin_cos();
    let (sin_a, cos_a) = azimuth.sin_cos();
    // x forward, y lateral, z up, which is the car and world convention here.
    [
        radius * cos_e * cos_a,
        radius * cos_e * sin_a,
        radius * sin_e,
    ]
}

/// The band around the horizon, as triangles.
///
/// `v = 1` at the horizon and `v = 0` at the top of the band, so the texture
/// stands the right way up. `u` wraps once around.
pub fn band_triangles(radius: f32) -> Vec<[DomeVertex; 3]> {
    let top = BAND_TOP_DEGREES.to_radians();
    let mut out = Vec::with_capacity(DOME_SEGMENTS * BAND_ROWS * 2);
    for row in 0..BAND_ROWS {
        let (e0, e1) = (
            top * row as f32 / BAND_ROWS as f32,
            top * (row + 1) as f32 / BAND_ROWS as f32,
        );
        let (v0, v1) = (
            1.0 - row as f32 / BAND_ROWS as f32,
            1.0 - (row + 1) as f32 / BAND_ROWS as f32,
        );
        for segment in 0..DOME_SEGMENTS {
            let (u0, u1) = (
                segment as f32 / DOME_SEGMENTS as f32,
                (segment + 1) as f32 / DOME_SEGMENTS as f32,
            );
            let (a0, a1) = (u0 * core::f32::consts::TAU, u1 * core::f32::consts::TAU);
            let bottom_left = (ring_point(a0, e0, radius), [u0, v0]);
            let bottom_right = (ring_point(a1, e0, radius), [u1, v0]);
            let top_left = (ring_point(a0, e1, radius), [u0, v1]);
            let top_right = (ring_point(a1, e1, radius), [u1, v1]);
            out.push([bottom_left, bottom_right, top_right]);
            out.push([bottom_left, top_right, top_left]);
        }
    }
    out
}

/// The cap over the top, as triangles, mapped polar: the square texture is a
/// disc seen from below, straight up at its centre.
pub fn cap_triangles(radius: f32) -> Vec<[DomeVertex; 3]> {
    let bottom = BAND_TOP_DEGREES.to_radians();
    let top = core::f32::consts::FRAC_PI_2;
    // How far from the middle of the texture a given elevation sits.
    let texture_radius = |elevation: f32| 0.5 * (top - elevation) / (top - bottom);
    let uv = |azimuth: f32, elevation: f32| {
        let r = texture_radius(elevation);
        let (sin_a, cos_a) = azimuth.sin_cos();
        [0.5 + r * cos_a, 0.5 + r * sin_a]
    };

    let mut out = Vec::with_capacity(DOME_SEGMENTS * CAP_RINGS * 2);
    for ring in 0..CAP_RINGS {
        let (e0, e1) = (
            bottom + (top - bottom) * ring as f32 / CAP_RINGS as f32,
            bottom + (top - bottom) * (ring + 1) as f32 / CAP_RINGS as f32,
        );
        for segment in 0..DOME_SEGMENTS {
            let (a0, a1) = (
                segment as f32 / DOME_SEGMENTS as f32 * core::f32::consts::TAU,
                (segment + 1) as f32 / DOME_SEGMENTS as f32 * core::f32::consts::TAU,
            );
            let inner_left = (ring_point(a0, e0, radius), uv(a0, e0));
            let inner_right = (ring_point(a1, e0, radius), uv(a1, e0));
            let outer_left = (ring_point(a0, e1, radius), uv(a0, e1));
            let outer_right = (ring_point(a1, e1, radius), uv(a1, e1));
            out.push([inner_left, inner_right, outer_right]);
            out.push([inner_left, outer_right, outer_left]);
        }
    }
    out
}

/// Where the dome shows the sky toward `direction`, as [`band_triangles`]
/// and [`cap_triangles`] map it: `(true, uv)` on the cap, `(false, uv)` on
/// the band, whose `u` wraps; `None` below the horizon, where the dome has
/// nothing. For the car's reflection of the sky (item 14, `car_light`).
pub fn dome_uv(direction: [f32; 3]) -> Option<(bool, [f32; 2])> {
    let across = direction[0].hypot(direction[1]);
    if direction[2] < 0.0 || across + direction[2] <= 0.0 {
        return None;
    }
    let elevation = direction[2].atan2(across);
    let azimuth = direction[1].atan2(direction[0]);
    let top = BAND_TOP_DEGREES.to_radians();
    if elevation < top {
        let turns = azimuth / core::f32::consts::TAU;
        Some((false, [turns - turns.floor(), 1.0 - elevation / top]))
    } else {
        let r =
            0.5 * (core::f32::consts::FRAC_PI_2 - elevation) / (core::f32::consts::FRAC_PI_2 - top);
        let (sin_a, cos_a) = azimuth.sin_cos();
        Some((true, [0.5 + r * cos_a, 0.5 + r * sin_a]))
    }
}

#[cfg(test)]
mod dome_tests {
    use super::*;

    fn length(point: [f32; 3]) -> f32 {
        (point[0] * point[0] + point[1] * point[1] + point[2] * point[2]).sqrt()
    }

    /// Every vertex has to sit on the sphere, or the dome creases.
    #[test]
    fn the_dome_is_a_sphere() {
        for triangle in band_triangles(DOME_RADIUS)
            .into_iter()
            .chain(cap_triangles(DOME_RADIUS))
        {
            for (point, _) in triangle {
                let error = (length(point) - DOME_RADIUS).abs();
                assert!(error < 1.0, "{point:?} is {error} off the sphere");
            }
        }
    }

    /// The band covers the horizon up to the handover and the cap takes it
    /// from there to straight up, with no gap and no overlap between them.
    #[test]
    fn the_band_and_the_cap_meet_exactly() {
        let handover = DOME_RADIUS * BAND_TOP_DEGREES.to_radians().sin();
        let band_top = band_triangles(DOME_RADIUS)
            .iter()
            .flatten()
            .map(|(point, _)| point[2])
            .fold(f32::MIN, f32::max);
        let cap_bottom = cap_triangles(DOME_RADIUS)
            .iter()
            .flatten()
            .map(|(point, _)| point[2])
            .fold(f32::MAX, f32::min);
        assert!(
            (band_top - handover).abs() < 1.0,
            "band stops at {band_top}"
        );
        assert!(
            (cap_bottom - handover).abs() < 1.0,
            "cap starts at {cap_bottom}"
        );

        // And the band reaches the horizon, or there is a hole under it.
        let band_bottom = band_triangles(DOME_RADIUS)
            .iter()
            .flatten()
            .map(|(point, _)| point[2])
            .fold(f32::MAX, f32::min);
        assert!(band_bottom.abs() < 1.0, "band floats at {band_bottom}");
    }

    /// The band texture stands up the right way and wraps exactly once.
    #[test]
    fn the_band_texture_is_the_right_way_up_and_wraps_once() {
        let band = band_triangles(DOME_RADIUS);
        for triangle in &band {
            for (point, uv) in triangle {
                assert!((0.0..=1.0).contains(&uv[0]), "u out of range: {uv:?}");
                assert!((0.0..=1.0).contains(&uv[1]), "v out of range: {uv:?}");
                // v = 1 is the horizon, v = 0 the top: height and v run
                // opposite ways.
                let expected = 1.0 - point[2] / (DOME_RADIUS * BAND_TOP_DEGREES.to_radians().sin());
                assert!(
                    (uv[1] - expected).abs() < 0.02,
                    "{uv:?} does not match height {}",
                    point[2]
                );
            }
        }
        let widest = band
            .iter()
            .flatten()
            .map(|(_, uv)| uv[0])
            .fold(f32::MIN, f32::max);
        assert!((widest - 1.0).abs() < 1e-5, "the band wraps {widest} times");
    }

    /// The cap is polar, so straight up is the middle of the texture and the
    /// rim is half a texture out from it.
    #[test]
    fn the_cap_is_mapped_from_its_middle() {
        let cap = cap_triangles(DOME_RADIUS);
        let mut saw_zenith = false;
        for triangle in &cap {
            for (point, uv) in triangle {
                let from_middle = ((uv[0] - 0.5).powi(2) + (uv[1] - 0.5).powi(2)).sqrt();
                assert!(from_middle <= 0.5 + 1e-4, "{uv:?} is outside the disc");
                if (point[2] - DOME_RADIUS).abs() < 1.0 {
                    saw_zenith = true;
                    assert!(from_middle < 1e-4, "straight up is not the texture middle");
                }
            }
        }
        assert!(saw_zenith, "the cap never reaches straight up");
    }

    #[test]
    fn the_dome_is_not_absurdly_heavy() {
        let triangles = band_triangles(DOME_RADIUS).len() + cap_triangles(DOME_RADIUS).len();
        assert_eq!(triangles, DOME_SEGMENTS * (BAND_ROWS + CAP_RINGS) * 2);
        assert!(triangles < 600, "{triangles} triangles for a sky");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const DYNTEX: &str = "../nfsu2/TRACKS/LOC4DYNTEX.BIN";
    const GLOBALB: &str = "../nfsu2/GLOBAL/GLOBALB.BUN";

    fn dyntex() -> Option<Vec<u8>> {
        fs::read(DYNTEX).ok()
    }

    /// The claim the whole module rests on. Every record of the material
    /// table in `GLOBALB.BUN` carries a name and its hash, so the file is an
    /// oracle for the hash function: a wrong function fails here rather than
    /// silently looking up nothing.
    #[test]
    fn the_hash_reproduces_every_material_name() {
        let Ok(raw) = fs::read(GLOBALB) else { return };
        let needle = 0x0013_5200u32.to_le_bytes();
        let mut checked = 0usize;
        let mut at = 0usize;
        while let Some(found) = raw[at..]
            .windows(4)
            .position(|window| window == needle)
            .map(|position| at + position)
        {
            at = found + 4;
            let Some(size) = u32_at(&raw, found + 4).map(|size| size as usize) else {
                continue;
            };
            if size == 0 || size % 0xA0 != 0 || found + 8 + size > raw.len() {
                continue;
            }
            for record in (found + 8..found + 8 + size).step_by(0xA0) {
                let hash = u32_at(&raw, record + 0x0C).unwrap_or(0);
                let bytes = &raw[record + 0x14..record + 0x14 + 0x1C];
                let end = bytes.iter().position(|&c| c == 0).unwrap_or(0);
                let Ok(name) = core::str::from_utf8(&bytes[..end]) else {
                    continue;
                };
                if name.is_empty() || hash == 0 {
                    continue;
                }
                assert_eq!(
                    bstring_hash(name),
                    hash,
                    "{name} hashes to 0x{:08X}, the file says 0x{hash:08X}",
                    bstring_hash(name)
                );
                checked += 1;
            }
            if checked >= 180 {
                break;
            }
        }
        assert!(checked >= 180, "only {checked} names checked");
    }

    /// A few hashes written out, so a change to the function is caught even
    /// with no install present.
    #[test]
    fn the_sky_names_hash_to_known_values() {
        assert_eq!(bstring_hash("SKY_NIGHT_A"), 0x8A9A_05CF);
        assert_eq!(bstring_hash("SKY_NIGHT_A_CAP"), 0xB0EB_9302);
        assert_eq!(bstring_hash("SKY_SUNSET_A"), 0x27F1_86B7);
        assert_eq!(bstring_hash("SKY_SUNRISE_A"), 0x2414_A01E);
        assert_eq!(bstring_hash("CHROME"), 0x5494_9AFD);
    }

    #[test]
    fn the_directory_has_every_block_in_the_file() {
        let Some(data) = dyntex() else { return };
        let blocks = block_directory(&data);
        assert_eq!(blocks.len(), 58, "the file ships 58 blocks");
        for block in &blocks {
            assert!(
                block.offset + block.packed <= data.len(),
                "block 0x{:08X} runs off the end of the file",
                block.hash
            );
            assert!(block.packed > 0 && block.unpacked > block.packed);
        }
    }

    /// The decisive one: the night sky comes out of the file with the name,
    /// size and format the executable asks for.
    #[test]
    fn the_night_sky_decodes() {
        let Some(data) = dyntex() else { return };

        let band = load(&data, NIGHT).expect("SKY_NIGHT_A");
        assert_eq!(band.name, "SKY_NIGHT_A");
        assert_eq!(band.hash, bstring_hash(NIGHT));
        assert_eq!((band.width, band.height), (512, 128));
        assert_eq!(band.format_name(), "DXT1");
        assert_eq!(band.mips, 6);
        // 512x128 DXT1 is half a byte a pixel, and the payload carries the
        // whole mip chain.
        assert_eq!(band.pixels.len(), 43_648);

        let cap = load(&data, NIGHT_CAP).expect("SKY_NIGHT_A_CAP");
        assert_eq!(cap.name, "SKY_NIGHT_A_CAP");
        assert_eq!((cap.width, cap.height), (256, 256));
        assert_eq!(cap.format_name(), "DXT3");
        assert_eq!(cap.mips, 6);
        assert_eq!(cap.pixels.len(), 87_360);
    }

    /// Two codecs in one file, which is why dispatching on the magic matters.
    #[test]
    fn the_skies_do_not_all_use_one_codec() {
        let Some(data) = dyntex() else { return };
        let directory = block_directory(&data);
        let magic = |name: &str| {
            let block = directory
                .iter()
                .find(|block| block.hash == bstring_hash(name))
                .unwrap_or_else(|| panic!("{name} is not in the directory"));
            data[block.offset..block.offset + 4].to_vec()
        };
        assert_eq!(magic(NIGHT), b"JDLZ");
        assert_eq!(magic(NIGHT_CAP), b"JDLZ");
        assert_eq!(magic("SKY_SUNRISE_A"), b"HUFF");
        assert_eq!(magic("SKY_SUNSET_A"), b"HUFF");

        // And both codecs produce a texture, not just a buffer.
        for name in ["SKY_SUNRISE_A", "SKY_SUNSET_A"] {
            let sky = load(&data, name).unwrap_or_else(|| panic!("{name}"));
            assert_eq!(sky.name, name);
            assert_eq!((sky.width, sky.height), (512, 128));
        }
    }

    /// The sky has to arrive as something the existing texture pipeline can
    /// upload, or it needs an upload path of its own and a second set of bugs.
    #[test]
    fn the_sky_becomes_an_ordinary_world_texture() {
        use crate::world_tpk::WorldTexFormat;
        let Some(data) = dyntex() else { return };

        let band = as_world_texture(&load(&data, NIGHT).expect("band")).expect("band converts");
        assert_eq!(band.format, WorldTexFormat::Dxt1);
        assert_eq!((band.width, band.height), (512, 128));
        // The CPU fallback is the whole top mip at four bytes a texel.
        assert_eq!(band.rgba.len(), 512 * 128 * 4);
        let compressed = band.compressed.as_ref().expect("keeps its payload");
        assert_eq!(compressed.mip_levels, 6);
        assert_eq!(compressed.payload.len(), 43_648);

        let cap = as_world_texture(&load(&data, NIGHT_CAP).expect("cap")).expect("cap converts");
        assert_eq!(cap.format, WorldTexFormat::Dxt3);
        assert_eq!(cap.rgba.len(), 256 * 256 * 4);

        // And it is a picture rather than one flat colour, which is the check
        // that would catch a wrong offset producing plausible-looking bytes.
        let first = &band.rgba[..4];
        assert!(
            band.rgba.chunks_exact(4).any(|texel| texel != first),
            "the band decoded to a single flat colour"
        );
    }

    #[test]
    fn a_name_that_is_not_in_the_file_is_none() {
        let Some(data) = dyntex() else { return };
        assert!(load(&data, "SKY_NOT_A_REAL_TEXTURE").is_none());
    }

    /// `dome_uv` reads the dome as it is drawn: every vertex's direction
    /// comes back to the vertex's own texture coordinate.
    #[test]
    fn the_sky_toward_a_vertex_is_its_own_texel() {
        for (triangles, cap) in [
            (band_triangles(DOME_RADIUS), false),
            (cap_triangles(DOME_RADIUS), true),
        ] {
            for (point, uv) in triangles.into_iter().flatten() {
                let (on_cap, found) = dome_uv(point).expect("above the horizon");
                if (point[2] - DOME_RADIUS * BAND_TOP_DEGREES.to_radians().sin()).abs() < 1.0 {
                    continue; // the handover, which either side may claim
                }
                assert_eq!(on_cap, cap, "{point:?}");
                let du = (found[0] - uv[0]).abs();
                let du = du.min((1.0 - du).abs());
                // Straight up has no azimuth; the cap's middle is any angle.
                if (point[2] - DOME_RADIUS).abs() > 1.0 {
                    assert!(
                        du < 1e-3 && (found[1] - uv[1]).abs() < 1e-3,
                        "{point:?}: {found:?} against {uv:?}"
                    );
                }
            }
        }
        assert_eq!(dome_uv([1.0, 0.0, -0.1]), None);
    }
}
