use crate::world_tpk::{WorldTexFormat, WorldTextureEntry, WorldTpk};

use std::borrow::Cow;
use std::error::Error;
use std::fmt;

#[derive(Debug)]
pub struct WorldTextureDecodeError(String);

impl fmt::Display for WorldTextureDecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Error for WorldTextureDecodeError {}

type Result<T> = std::result::Result<T, WorldTextureDecodeError>;

fn err(message: impl Into<String>) -> WorldTextureDecodeError {
    WorldTextureDecodeError(message.into())
}

#[derive(Debug, Clone)]
pub struct CompressedWorldTexture {
    pub format: WorldTexFormat,
    pub mip_levels: u32,
    pub payload: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct PalettedWorldTexture {
    pub mip_levels: u32,
    pub indices: Vec<u8>,
    pub palette_rgba: Vec<u8>,
    /// A road's palette alpha, the reflectivity `IDI_WORLDREFLECT_FX` weighs
    /// the mirrored coronas by (`t0.a v0.a`, item 57): kept beside the
    /// palette, whose own alpha stays opened to 255 so every pass and the
    /// alpha evidence see the road as the opaque texture it draws as. Only
    /// on a texture [`is_reflective`] says is a road.
    pub reflectivity: Option<Vec<u8>>,
}

/// Whether a texture's alpha is a road's reflectivity rather than coverage:
/// blend 0 with the alpha-test byte 2, the forty textures of the world that
/// draw opaque and carry their palette alpha only for the reflection
/// (`tools/research-run41-42/LIGHTS.md` 1.2 and 4). Which solids the
/// original gives `IDI_WORLDREFLECT_FX` (a solid's `+0x3C`) is not traced;
/// this reads the textures, inferred.
pub fn is_reflective(blend: u8, alpha_test: u8) -> bool {
    blend == 0 && alpha_test == 2
}

impl CompressedWorldTexture {
    /// BC1/DXT1 only produces transparent texels when a three-colour block
    /// (colour0 <= colour1) actually uses selector 3. Opaque world materials
    /// used to have those texels forced opaque after CPU decoding, so they
    /// cannot safely take the direct UBC1 path when this returns true.
    pub fn dxt1_has_transparent_texels(&self) -> bool {
        if self.format != WorldTexFormat::Dxt1 {
            return false;
        }

        self.payload.chunks_exact(8).any(|block| {
            let colour0 = u16::from_le_bytes([block[0], block[1]]);
            let colour1 = u16::from_le_bytes([block[2], block[3]]);
            if colour0 > colour1 {
                return false;
            }

            let selectors = u32::from_le_bytes([block[4], block[5], block[6], block[7]]);
            (0..16).any(|pixel| ((selectors >> (pixel * 2)) & 3) == 3)
        })
    }

    /// Reports whether the compressed alpha channel can make any texel less
    /// than fully opaque. Opaque world materials use their alpha bits as masks
    /// or auxiliary data in several NFSU2 texture families; those textures
    /// must take the RGBA path so upload can force alpha to 255.
    pub fn has_non_opaque_alpha(&self) -> bool {
        match self.format {
            WorldTexFormat::Dxt1 => self.dxt1_has_transparent_texels(),
            WorldTexFormat::Dxt3 => self
                .payload
                .chunks_exact(16)
                .any(|block| block[..8].iter().any(|alpha| *alpha != 0xff)),
            // A pair of 255 endpoints makes every BC3 interpolant opaque.
            // Other endpoint pairs may still select only opaque entries, but
            // treating those as alpha-bearing is the safe world-render choice.
            WorldTexFormat::Dxt5 => self
                .payload
                .chunks_exact(16)
                .any(|block| block[0] != 0xff || block[1] != 0xff),
            _ => false,
        }
    }

    /// Counts alpha texels at the extremes against the total, so a caller can
    /// tell a cut-out mask from a continuous material channel.
    ///
    /// Returns `(extreme, total)`. DXT1 is excluded because its alpha is one
    /// bit and the question does not arise.
    fn alpha_extremes(&self) -> (usize, usize) {
        let mut extreme = 0usize;
        let mut total = 0usize;
        match self.format {
            WorldTexFormat::Dxt3 => {
                for block in self.payload.chunks_exact(16) {
                    for byte in &block[..8] {
                        for nibble in [byte & 0x0f, byte >> 4] {
                            total += 1;
                            if nibble == 0 || nibble == 0x0f {
                                extreme += 1;
                            }
                        }
                    }
                }
            }
            WorldTexFormat::Dxt5 => {
                for block in self.payload.chunks_exact(16) {
                    let (a0, a1) = (block[0], block[1]);
                    let selectors = u64::from_le_bytes([
                        block[2], block[3], block[4], block[5], block[6], block[7], 0, 0,
                    ]);
                    for pixel in 0..16 {
                        let selector = ((selectors >> (pixel * 3)) & 7) as u8;
                        // BC3 reserves selectors 6 and 7 for literal 0 and 255
                        // when the endpoints are not descending.
                        let alpha = match (a0 > a1, selector) {
                            (_, 0) => a0,
                            (_, 1) => a1,
                            (false, 6) => 0,
                            (false, 7) => 255,
                            (true, n) => {
                                let numerator =
                                    (8 - n as u16) * a0 as u16 + (n as u16 - 1) * a1 as u16;
                                (numerator / 7) as u8
                            }
                            (false, n) => {
                                let numerator =
                                    (6 - n as u16) * a0 as u16 + (n as u16 - 1) * a1 as u16;
                                (numerator / 5) as u8
                            }
                        };
                        total += 1;
                        if alpha == 0 || alpha == 255 {
                            extreme += 1;
                        }
                    }
                }
            }
            _ => {}
        }
        (extreme, total)
    }
}

/// What a texture's alpha channel is actually for.
///
/// NFSU2 uses the alpha channel for two unrelated jobs and the difference is
/// not in the name. A chain-link fence, a crane lattice or a leaf card cuts
/// holes; `ARC_FACTORYBRICK_01` carries a continuous material mask across
/// solid brick. Rendering the first as opaque fills its holes with black, and
/// the second as a cutout makes a wall you can see through, and v29 through
/// v36 have hit both in turn by arguing from the object's name.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TextureAlphaShape {
    /// No upload path this texture can take produces a texel below full
    /// opacity.
    Opaque,
    /// Alpha is a mask: effectively every texel is either clear or solid.
    PunchThrough,
    /// Alpha takes intermediate values across the image, so it is a material
    /// channel and not an outline.
    Continuous,
}

/// The share of alpha texels that must sit at 0 or full for a texture to read
/// as a cut-out mask. Measured over Bayview, the two populations are not close
/// to this line from either side, so its exact value is not load-bearing.
const PUNCH_THROUGH_SHARE: f64 = 0.95;

#[derive(Debug, Clone)]
pub struct DecodedWorldTexture {
    pub hash: u32,
    pub name: String,

    pub width: u16,
    pub height: u16,

    pub format: WorldTexFormat,

    pub rgba: Vec<u8>,

    /// Original block-compressed payload, retained only when its complete
    /// mip layout can be proven from the TPK metadata. The regular RGBA copy
    /// remains the safe baseline for the Vita A/B experiment.
    pub compressed: Option<CompressedWorldTexture>,

    /// Original P8 mip indices and their 256-colour palette. Keeping these
    /// separate lets the Vita use one byte per texel and the source mip chain
    /// instead of expanding only the largest level to a 32-bit RGBA texture.
    pub paletted: Option<PalettedWorldTexture>,

    /// The pack's blend and alpha-test bytes (`+0x56`, `+0x55`), which the
    /// original draws a material by (`0x5BCC30`): the cook's pass. 0 on a
    /// texture that did not come out of a pack's own record.
    pub blend: u8,
    pub alpha_test: u8,
}

impl DecodedWorldTexture {
    /// Whether anything this texture can put on screen is less than fully
    /// opaque.
    ///
    /// The compressed payload is asked first because it is what the GPU
    /// samples whenever the direct UBC path is taken; the CPU-decoded RGBA
    /// answers for the paletted and fallback paths. A texture that answers
    /// `false` cannot be an alpha cutout however its material is named, and
    /// [`crate::world_semantics::world_alpha_mode_for_material`] uses exactly
    /// that to refuse a cutout classification the data does not support.
    pub fn carries_transparency(&self) -> bool {
        self.alpha_shape() != TextureAlphaShape::Opaque
    }

    /// What this texture's alpha channel is for, decided from the payload the
    /// GPU will actually sample.
    ///
    /// Asked of the compressed chain first, because that is what the direct
    /// UBC path uploads; then the palette, for P8; then the decoded texels.
    /// Whether this texture's alpha is a road's reflectivity (item 57).
    pub fn reflective(&self) -> bool {
        is_reflective(self.blend, self.alpha_test)
    }

    /// The palette to upload: a road's with its reflectivity in the alpha,
    /// which it draws opaque with; any other's as decoded.
    pub fn upload_palette(&self) -> Option<std::borrow::Cow<'_, [u8]>> {
        let paletted = self.paletted.as_ref()?;
        Some(match &paletted.reflectivity {
            Some(alpha) if alpha.len() * 4 == paletted.palette_rgba.len() => {
                let mut palette = paletted.palette_rgba.clone();
                for (colour, &a) in palette.chunks_exact_mut(4).zip(alpha) {
                    colour[3] = a;
                }
                std::borrow::Cow::Owned(palette)
            }
            _ => std::borrow::Cow::Borrowed(&paletted.palette_rgba[..]),
        })
    }

    pub fn alpha_shape(&self) -> TextureAlphaShape {
        if let Some(compressed) = &self.compressed {
            if !compressed.has_non_opaque_alpha() {
                return TextureAlphaShape::Opaque;
            }
            // BC1 alpha is a single bit, so it cannot be anything else.
            if compressed.format == WorldTexFormat::Dxt1 {
                return TextureAlphaShape::PunchThrough;
            }
            let (extreme, total) = compressed.alpha_extremes();
            return Self::shape_from_extremes(extreme, total);
        }
        if let Some(paletted) = &self.paletted {
            return Self::shape_from_alpha(
                paletted.palette_rgba.chunks_exact(4).map(|entry| entry[3]),
            );
        }
        Self::shape_from_alpha(self.rgba.chunks_exact(4).map(|texel| texel[3]))
    }

    fn shape_from_alpha(alpha: impl Iterator<Item = u8>) -> TextureAlphaShape {
        let mut extreme = 0usize;
        let mut total = 0usize;
        let mut any_clear = false;
        for value in alpha {
            total += 1;
            if value == 0 || value == 255 {
                extreme += 1;
            }
            any_clear |= value != 255;
        }
        if !any_clear {
            return TextureAlphaShape::Opaque;
        }
        Self::shape_from_extremes(extreme, total)
    }

    fn shape_from_extremes(extreme: usize, total: usize) -> TextureAlphaShape {
        if total == 0 {
            return TextureAlphaShape::Opaque;
        }
        if extreme as f64 >= PUNCH_THROUGH_SHARE * total as f64 {
            TextureAlphaShape::PunchThrough
        } else {
            TextureAlphaShape::Continuous
        }
    }

    /// Returns an RGBA upload source. Vita builds defer DXT expansion while
    /// a proven compressed chain is available; this method supplies the safe
    /// fallback only if the native UBC1 allocation is rejected or unsuitable.
    pub fn rgba_for_upload(&self) -> Result<Cow<'_, [u8]>> {
        if !self.rgba.is_empty() {
            return Ok(Cow::Borrowed(&self.rgba));
        }

        // A cooked P8 texture ships as indices plus palette and nothing else;
        // expanding the top mip through the palette is the fallback when the
        // native paletted upload is refused.
        if let Some(paletted) = &self.paletted {
            let texels = self.width as usize * self.height as usize;
            let indices = paletted
                .indices
                .get(..texels)
                .ok_or_else(|| err(format!("{:08X}: paletted top mip is truncated", self.hash)))?;
            if paletted.palette_rgba.len() < 256 * 4 {
                return Err(err(format!("{:08X}: palette is short", self.hash)));
            }
            let mut rgba = Vec::with_capacity(texels * 4);
            for &index in indices {
                let at = index as usize * 4;
                rgba.extend_from_slice(&paletted.palette_rgba[at..at + 4]);
            }
            return Ok(Cow::Owned(rgba));
        }

        let compressed = self.compressed.as_ref().ok_or_else(|| {
            err(format!(
                "{:08X}: deferred texture has no source payload",
                self.hash
            ))
        })?;
        let block_bytes = match compressed.format {
            WorldTexFormat::Dxt1 => 8,
            WorldTexFormat::Dxt3 | WorldTexFormat::Dxt5 => 16,
            _ => {
                return Err(err(format!(
                    "{:08X}: deferred {:?} RGBA fallback is unsupported",
                    self.hash, compressed.format
                )))
            }
        };
        let top_mip_size =
            expected_dxt_bytes(self.width as usize, self.height as usize, block_bytes);
        let top_mip = compressed.payload.get(..top_mip_size).ok_or_else(|| {
            err(format!(
                "{:08X}: deferred {} top mip is truncated",
                self.hash,
                compressed.format.name(),
            ))
        })?;
        let rgba = match compressed.format {
            WorldTexFormat::Dxt1 => gizmo_nfs::texture::dxt::decode_dxt1(
                top_mip,
                self.width as usize,
                self.height as usize,
            ),
            WorldTexFormat::Dxt3 => gizmo_nfs::texture::dxt::decode_dxt3(
                top_mip,
                self.width as usize,
                self.height as usize,
            ),
            WorldTexFormat::Dxt5 => gizmo_nfs::texture::dxt::decode_dxt5(
                top_mip,
                self.width as usize,
                self.height as usize,
            ),
            _ => unreachable!(),
        };
        if rgba.len() != self.width as usize * self.height as usize * 4 {
            return Err(err(format!(
                "{:08X}: deferred DXT1 decoder returned an invalid RGBA size",
                self.hash
            )));
        }
        Ok(Cow::Owned(rgba))
    }
}

fn range<'a>(data: &'a [u8], start: usize, size: usize, what: &str) -> Result<&'a [u8]> {
    let end = start
        .checked_add(size)
        .ok_or_else(|| err(format!("{what}: range overflow")))?;

    data.get(start..end).ok_or_else(|| {
        err(format!("{what}: ") + &format!("0x{start:X}..0x{end:X} ") + "outside file")
    })
}

fn expected_dxt_bytes(width: usize, height: usize, block_bytes: usize) -> usize {
    width.div_ceil(4) * height.div_ceil(4) * block_bytes
}

fn compressed_mip_levels(
    width: usize,
    height: usize,
    block_bytes: usize,
    chain_size: usize,
) -> Option<u32> {
    if width == 0 || height == 0 || chain_size == 0 {
        return None;
    }

    let mut mip_width = width;
    let mut mip_height = height;
    let mut accumulated = 0usize;
    let mut levels = 0u32;

    loop {
        let level_size = mip_width
            .div_ceil(4)
            .checked_mul(mip_height.div_ceil(4))?
            .checked_mul(block_bytes)?;
        accumulated = accumulated.checked_add(level_size)?;
        levels += 1;

        if accumulated == chain_size {
            return Some(levels);
        }
        if accumulated > chain_size || (mip_width == 1 && mip_height == 1) {
            return None;
        }

        mip_width = (mip_width / 2).max(1);
        mip_height = (mip_height / 2).max(1);
    }
}

fn paletted_mip_levels(width: usize, height: usize, chain_size: usize) -> Option<u32> {
    if width == 0 || height == 0 || chain_size == 0 {
        return None;
    }
    let mut mip_width = width;
    let mut mip_height = height;
    let mut accumulated = 0usize;
    let mut levels = 0u32;
    loop {
        accumulated = accumulated.checked_add(mip_width.checked_mul(mip_height)?)?;
        levels += 1;
        if accumulated == chain_size {
            return Some(levels);
        }
        if accumulated > chain_size || (mip_width == 1 && mip_height == 1) {
            return None;
        }
        mip_width = (mip_width / 2).max(1);
        mip_height = (mip_height / 2).max(1);
    }
}

fn decode_p8_palette(data: &[u8], tpk: &WorldTpk, entry: &WorldTextureEntry) -> Result<Vec<u8>> {
    if entry.palette_size != 0x400 {
        return Err(err(format!(
            "{:08X}: P8 palette size 0x{:X}, expected 0x400",
            entry.hash, entry.palette_size,
        )));
    }
    let palette_start = entry.pixel_payload_offset + entry.palette_placement as usize;
    let source = range(data, palette_start, 0x400, "P8 palette")?;
    let mut rgba = Vec::with_capacity(0x400);
    for colour in source.chunks_exact(4) {
        // Source entries are B,G,R,aux. The auxiliary byte is not ordinary
        // alpha on measured world roads, which are opaque in the base game.
        rgba.extend_from_slice(&[colour[2], colour[1], colour[0], 255]);
    }
    Ok(rgba)
}

/// A P8 palette's fourth bytes, 256 of them.
fn palette_alpha(data: &[u8], entry: &WorldTextureEntry) -> Result<Vec<u8>> {
    let palette_start = entry.pixel_payload_offset + entry.palette_placement as usize;
    let source = range(data, palette_start, 0x400, "P8 palette")?;
    Ok(source.chunks_exact(4).map(|colour| colour[3]).collect())
}

fn decode_p8(data: &[u8], tpk: &WorldTpk, entry: &WorldTextureEntry) -> Result<Vec<u8>> {
    let width = entry.width as usize;

    let height = entry.height as usize;

    let expected_pixels = width * height;

    if entry.top_mip_size as usize != expected_pixels {
        return Err(err(format!(
            "{:08X}: P8 top mip {} != {}x{} = {}",
            entry.hash, entry.top_mip_size, width, height, expected_pixels,
        )));
    }

    let image_start = entry.pixel_payload_offset + entry.image_placement as usize;
    let indices = range(data, image_start, expected_pixels, "P8 image")?;
    let palette = decode_p8_palette(data, tpk, entry)?;

    let mut rgba = Vec::with_capacity(expected_pixels * 4);

    for &index in indices {
        let p = index as usize * 4;

        // World P8 palette bytes:
        // B, G, R, unknown.
        //
        // RGB is proven by our Bayview
        // reconstruction. The fourth byte
        // does NOT behave like normal alpha
        // for these road textures, so keep
        // the current render path opaque
        // until its semantics are proven.
        rgba.extend_from_slice(&palette[p..p + 4]);
    }

    Ok(rgba)
}

/// The texture keyed `hash` out of the first of `packs` (whole TPK
/// containers) that holds it, decoded.
pub fn find_in_packs(packs: &[impl AsRef<[u8]>], hash: u32) -> Option<DecodedWorldTexture> {
    packs.iter().find_map(|bytes| {
        let bytes = bytes.as_ref();
        let tpk = crate::world_tpk::parse_world_tpk(bytes).ok()?;
        let entry = tpk.entry(hash)?;
        decode_world_texture(bytes, &tpk, entry).ok()
    })
}

/// The top mip of the texture keyed `hash` in `packs` when it is stored as
/// D3DFMT_A8R8G8B8 (format `0x15`, B, G, R, A in memory) or X8R8G8B8
/// (`0x16`, alpha taken as 255), which `decode_world_texture` does not
/// take: `HEADLIGHTS` in GLOBALB, the headlamps' pool
/// (`tools/research-run45/headtex.py`), and front-end art
/// (`tools/research-run46-51/fengtex.py`). Width, height, RGBA.
pub fn find_argb_in_packs<P: AsRef<[u8]>>(packs: &[P], hash: u32) -> Option<(u16, u16, Vec<u8>)> {
    packs.iter().find_map(|bytes| {
        let bytes = bytes.as_ref();
        let tpk = crate::world_tpk::parse_world_tpk(bytes).ok()?;
        argb_entry(bytes, tpk.entry(hash)?)
    })
}

/// [`find_argb_in_packs`] for one entry of a pack already parsed.
pub fn argb_entry(bytes: &[u8], entry: &WorldTextureEntry) -> Option<(u16, u16, Vec<u8>)> {
    {
        let opaque = match entry.format {
            WorldTexFormat::Unknown(0x15) => false,
            WorldTexFormat::Unknown(0x16) => true,
            _ => return None,
        };
        let texels = usize::from(entry.width) * usize::from(entry.height);
        let start = entry.pixel_payload_offset + entry.image_placement as usize;
        let image = bytes.get(start..start + texels * 4)?;
        // Refused rather than aborted where the heap has no room (run
        // 0239's dump: a 4 MiB `PC_LOAD` in a fragmented heap).
        let mut rgba = Vec::new();
        rgba.try_reserve_exact(texels * 4).ok()?;
        rgba.extend(image.chunks_exact(4).flat_map(|texel| {
            [
                texel[2],
                texel[1],
                texel[0],
                if opaque { 255 } else { texel[3] },
            ]
        }));
        Some((entry.width, entry.height, rgba))
    }
}

/// The texture keyed `hash` out of `packs` with its own alpha: a P8
/// palette's fourth byte kept, which `decode_p8_palette` opens to 255 for
/// the world's roads. The front end's art (`feng`) draws over at it: the
/// menus' rounded corners and the icon highlight's glow.
pub fn find_with_alpha_in_packs<P: AsRef<[u8]>>(
    packs: &[P],
    hash: u32,
) -> Option<DecodedWorldTexture> {
    packs.iter().find_map(|bytes| {
        let bytes = bytes.as_ref();
        let tpk = crate::world_tpk::parse_world_tpk(bytes).ok()?;
        with_alpha_entry(bytes, &tpk, tpk.entry(hash)?)
    })
}

/// [`find_with_alpha_in_packs`] for one entry of a pack already parsed.
pub fn with_alpha_entry(
    bytes: &[u8],
    tpk: &crate::world_tpk::WorldTpk,
    entry: &WorldTextureEntry,
) -> Option<DecodedWorldTexture> {
    {
        let mut texture = decode_world_texture(bytes, tpk, entry).ok()?;
        if entry.format == WorldTexFormat::P8 && entry.palette_size == 0x400 {
            let start = entry.pixel_payload_offset + entry.palette_placement as usize;
            let aux = bytes.get(start..start + 0x400)?;
            let alpha = aux
                .chunks_exact(4)
                .map(|colour| colour[3])
                .collect::<Vec<_>>();
            if let Some(paletted) = texture.paletted.as_mut() {
                for (colour, &a) in paletted.palette_rgba.chunks_exact_mut(4).zip(&alpha) {
                    colour[3] = a;
                }
                let pixels = usize::from(texture.width) * usize::from(texture.height);
                for (pixel, &index) in texture
                    .rgba
                    .chunks_exact_mut(4)
                    .zip(paletted.indices.iter().take(pixels))
                {
                    pixel[3] = alpha[usize::from(index)];
                }
            }
        }
        Some(texture)
    }
}

/// The texture keyed `hash` out of `packs`, its colour premultiplied by its
/// alpha: for a texture the original adds at SRCALPHA/ONE, drawn here at
/// ONE/ONE, which discards the alpha. A P8 palette's fourth byte is that
/// alpha (the coronas' `HEADLIGHTFLAREOUTER` runs 0 to 200 in it), though
/// `decode_p8_palette` opens it to 255 for the world's opaque roads, so it
/// is read again here.
pub fn find_premultiplied_in_packs(
    packs: &[impl AsRef<[u8]>],
    hash: u32,
) -> Option<DecodedWorldTexture> {
    packs.iter().find_map(|bytes| {
        let bytes = bytes.as_ref();
        let tpk = crate::world_tpk::parse_world_tpk(bytes).ok()?;
        let entry = tpk.entry(hash)?;
        let mut texture = decode_world_texture(bytes, &tpk, entry).ok()?;
        let scale =
            |channel: u8, alpha: u8| ((u16::from(channel) * u16::from(alpha) + 127) / 255) as u8;
        if entry.format == WorldTexFormat::P8 && entry.palette_size == 0x400 {
            let start = entry.pixel_payload_offset + entry.palette_placement as usize;
            let aux = bytes.get(start..start + 0x400)?;
            let alpha = aux
                .chunks_exact(4)
                .map(|colour| colour[3])
                .collect::<Vec<_>>();
            if let Some(paletted) = texture.paletted.as_mut() {
                for (colour, &a) in paletted.palette_rgba.chunks_exact_mut(4).zip(&alpha) {
                    for channel in &mut colour[..3] {
                        *channel = scale(*channel, a);
                    }
                }
                let pixels = usize::from(texture.width) * usize::from(texture.height);
                for (pixel, &index) in texture
                    .rgba
                    .chunks_exact_mut(4)
                    .zip(paletted.indices.iter().take(pixels))
                {
                    let a = alpha[usize::from(index)];
                    for channel in &mut pixel[..3] {
                        *channel = scale(*channel, a);
                    }
                }
            }
        } else {
            // Anything else goes up as RGBA, premultiplied the same way.
            texture.rgba = texture.rgba_for_upload().ok()?.into_owned();
            texture.compressed = None;
            texture.paletted = None;
            for pixel in texture.rgba.chunks_exact_mut(4) {
                let a = pixel[3];
                for channel in &mut pixel[..3] {
                    *channel = scale(*channel, a);
                }
            }
        }
        Some(texture)
    })
}

/// How the texture keyed `hash` blends, `+0x56` of its info record, out of
/// the first of `packs` that holds it: 2 adds, 1 draws over.
pub fn find_blend_in_packs(packs: &[impl AsRef<[u8]>], hash: u32) -> Option<u8> {
    packs.iter().find_map(|bytes| {
        let bytes = bytes.as_ref();
        let tpk = crate::world_tpk::parse_world_tpk(bytes).ok()?;
        tpk.entry(hash).map(|entry| entry.blend)
    })
}

impl DecodedWorldTexture {
    /// The mean of its top level's colour, alpha left out.
    pub fn mean_rgb(&self) -> Option<[u8; 3]> {
        let rgba = self.rgba_for_upload().ok()?;
        let pixels = rgba.len() / 4;
        if pixels == 0 {
            return None;
        }
        let mut sum = [0u64; 3];
        for pixel in rgba.chunks_exact(4) {
            for channel in 0..3 {
                sum[channel] += u64::from(pixel[channel]);
            }
        }
        Some(sum.map(|value| (value / pixels as u64) as u8))
    }
}

pub fn decode_world_texture(
    data: &[u8],
    tpk: &WorldTpk,
    entry: &WorldTextureEntry,
) -> Result<DecodedWorldTexture> {
    let width = entry.width as usize;

    let height = entry.height as usize;

    if width == 0 || height == 0 {
        return Err(err(format!("{:08X}: zero dimensions", entry.hash)));
    }

    let image_start = entry.pixel_payload_offset + entry.image_placement as usize;

    let image = range(data, image_start, entry.top_mip_size as usize, "top mip")?;

    let block_bytes = match entry.format {
        WorldTexFormat::Dxt1 => Some(8),
        WorldTexFormat::Dxt3 | WorldTexFormat::Dxt5 => Some(16),
        _ => None,
    };
    let compressed = if let Some(block_bytes) = block_bytes {
        let chain_size = entry.image_chain_size as usize;
        compressed_mip_levels(width, height, block_bytes, chain_size)
            .map(|mip_levels| {
                let payload = range(data, image_start, chain_size, "DXT mip chain")?.to_vec();

                Ok(CompressedWorldTexture {
                    format: entry.format,
                    mip_levels,
                    payload,
                })
            })
            .transpose()?
    } else {
        None
    };

    let paletted = if entry.format == WorldTexFormat::P8 {
        let chain_size = entry.image_chain_size as usize;
        paletted_mip_levels(width, height, chain_size)
            .map(|mip_levels| {
                Ok(PalettedWorldTexture {
                    mip_levels,
                    indices: range(data, image_start, chain_size, "P8 mip chain")?.to_vec(),
                    palette_rgba: decode_p8_palette(data, tpk, entry)?,
                    reflectivity: if is_reflective(entry.blend, entry.alpha_test) {
                        Some(palette_alpha(data, entry)?)
                    } else {
                        None
                    },
                })
            })
            .transpose()?
    } else {
        None
    };

    if let Some(block_bytes) = block_bytes {
        let expected = expected_dxt_bytes(width, height, block_bytes);
        if image.len() != expected {
            return Err(err(format!(
                "{:08X}: {} top mip {} != expected {}",
                entry.hash,
                entry.format.name(),
                image.len(),
                expected,
            )));
        }
    }

    // On Vita, keep a proven DXT chain compressed through the whole load and
    // upload path. PC tools still receive RGBA exactly as before. If GXM later
    // rejects the native texture, rgba_for_upload performs a one-off fallback.
    let defer_dxt_rgba = cfg!(all(target_arch = "arm", target_vendor = "sony"))
        && block_bytes.is_some()
        && compressed.is_some();

    let rgba = if defer_dxt_rgba {
        Vec::new()
    } else {
        match entry.format {
            WorldTexFormat::P8 => decode_p8(data, tpk, entry)?,

            WorldTexFormat::Dxt1 => gizmo_nfs::texture::dxt::decode_dxt1(image, width, height),

            WorldTexFormat::Dxt3 => {
                let expected = expected_dxt_bytes(width, height, 16);

                if image.len() != expected {
                    return Err(err(format!(
                        "{:08X}: DXT3 top mip {} != expected {}",
                        entry.hash,
                        image.len(),
                        expected,
                    )));
                }

                gizmo_nfs::texture::dxt::decode_dxt3(image, width, height)
            }

            WorldTexFormat::Dxt5 => gizmo_nfs::texture::dxt::decode_dxt5(image, width, height),

            WorldTexFormat::Unknown(raw) => {
                return Err(err(format!(
                    "{:08X}: unsupported world texture format 0x{raw:08X}",
                    entry.hash
                )));
            }
        }
    };

    let expected_rgba = width * height * 4;

    if !defer_dxt_rgba && rgba.len() != expected_rgba {
        return Err(err(format!(
            "{:08X}: decoder returned {} RGBA bytes, expected {}",
            entry.hash,
            rgba.len(),
            expected_rgba,
        )));
    }

    Ok(DecodedWorldTexture {
        hash: entry.hash,
        name: entry.name.clone(),

        width: entry.width,
        height: entry.height,

        format: entry.format,

        rgba,

        compressed,
        paletted,

        blend: entry.blend,
        alpha_test: entry.alpha_test,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Item 57, `LIGHTS.md` 1.2 and 4: Y0's roads (blend 0, test byte 2) are
    /// P8 whose palette alpha is their reflectivity (1 to 200 on
    /// `RDP_ROADSTRIP_MC`, where the report rounded to 198). The decode
    /// keeps it beside the palette and leaves the palette opaque, so the
    /// passes and the alpha evidence see an opaque road; the upload's
    /// palette carries it.
    #[test]
    fn a_roads_palette_alpha_is_its_reflectivity() {
        let Ok(bundle) = std::fs::read("../nfsu2/TRACKS/L4RA.BUN") else {
            return;
        };
        let directory = crate::track_streamer::parse_track_streamer(&bundle).expect("directory");
        let record = directory.find_name("Y0").expect("Y0");
        let Ok(stream) = std::fs::read("../nfsu2/TRACKS/STREAML4RA.BUN") else {
            return;
        };
        let start = record.stream_offset as usize;
        let y0 = stream[start..start + record.stream_span as usize].to_vec();
        let tpk = crate::world_tpk::parse_world_tpk(&y0).expect("pack");
        let roads = tpk
            .entries
            .iter()
            .filter(|entry| is_reflective(entry.blend, entry.alpha_test))
            .collect::<Vec<_>>();
        assert!(!roads.is_empty(), "no road textures in Y0");
        let mut checked = 0;
        for entry in roads {
            let texture = decode_world_texture(&y0, &tpk, entry).expect("decodes");
            assert!(texture.reflective(), "{}", entry.name);
            let Some(paletted) = texture.paletted.as_ref() else {
                continue;
            };
            let alpha = paletted.reflectivity.as_ref().expect("kept");
            assert_eq!(alpha.len(), 256);
            assert!(paletted
                .palette_rgba
                .chunks_exact(4)
                .all(|colour| colour[3] == 255));
            let used = paletted
                .indices
                .iter()
                .take(usize::from(texture.width) * usize::from(texture.height))
                .map(|&index| alpha[usize::from(index)])
                .collect::<Vec<_>>();
            assert!(
                used.iter().any(|&a| a < 255) && used.iter().any(|&a| a > 0),
                "{}: {:?}",
                entry.name,
                (used.iter().min(), used.iter().max())
            );
            let upload = texture.upload_palette().unwrap();
            assert!(upload
                .chunks_exact(4)
                .zip(alpha)
                .all(|(colour, &a)| colour[3] == a));
            checked += 1;
        }
        assert!(checked > 0, "no paletted road");
    }

    #[test]
    fn infers_the_truncated_p34_dxt1_mip_chain() {
        assert_eq!(compressed_mip_levels(128, 256, 8, 21_824), Some(5),);
    }

    #[test]
    fn rejects_a_chain_that_does_not_end_on_a_mip_boundary() {
        assert_eq!(compressed_mip_levels(256, 256, 8, 43_681), None,);
    }

    #[test]
    fn infers_measured_p8_road_mip_chains() {
        assert_eq!(paletted_mip_levels(256, 256, 0x15540), Some(6));
        assert_eq!(paletted_mip_levels(64, 512, 0xAA00), Some(4));
        assert_eq!(paletted_mip_levels(64, 64, 0x1540), Some(4));
        assert_eq!(paletted_mip_levels(256, 256, 0x10001), None);
    }

    #[test]
    fn detects_only_used_dxt1_transparency_selectors() {
        let transparent = CompressedWorldTexture {
            format: WorldTexFormat::Dxt1,
            mip_levels: 1,
            payload: vec![0x00, 0x00, 0x01, 0x00, 0x03, 0x00, 0x00, 0x00],
        };
        assert!(transparent.dxt1_has_transparent_texels());

        let unused_transparent_mode = CompressedWorldTexture {
            format: WorldTexFormat::Dxt1,
            mip_levels: 1,
            payload: vec![0x00, 0x00, 0x01, 0x00, 0x02, 0x00, 0x00, 0x00],
        };
        assert!(!unused_transparent_mode.dxt1_has_transparent_texels());

        let four_colour = CompressedWorldTexture {
            format: WorldTexFormat::Dxt1,
            mip_levels: 1,
            payload: vec![0x02, 0x00, 0x01, 0x00, 0x03, 0x00, 0x00, 0x00],
        };
        assert!(!four_colour.dxt1_has_transparent_texels());
    }

    #[test]
    fn detects_compressed_alpha_that_opaque_world_uploads_must_strip() {
        let opaque_dxt3 = CompressedWorldTexture {
            format: WorldTexFormat::Dxt3,
            mip_levels: 1,
            payload: vec![0xff; 16],
        };
        assert!(!opaque_dxt3.has_non_opaque_alpha());

        let mut masked_dxt3 = opaque_dxt3.clone();
        masked_dxt3.payload[3] = 0x0f;
        assert!(masked_dxt3.has_non_opaque_alpha());

        let opaque_dxt5 = CompressedWorldTexture {
            format: WorldTexFormat::Dxt5,
            mip_levels: 1,
            payload: vec![0xff; 16],
        };
        assert!(!opaque_dxt5.has_non_opaque_alpha());

        let mut translucent_dxt5 = opaque_dxt5.clone();
        translucent_dxt5.payload[1] = 0x80;
        assert!(translucent_dxt5.has_non_opaque_alpha());
    }

    /// The evidence the cutout classification now rests on. Half the world's
    /// cutout-classified triangles bind a texture with no transparency in it
    /// at all, because the name needles match street lights on `STREET`,
    /// stone walls on `STNFENCE` and tree bark on the `XT_` family. Each
    /// source of truth has to answer for its own upload path, since the GPU
    /// samples the compressed payload directly when the UBC path is taken and
    /// never sees `rgba`.
    #[test]
    fn a_texture_can_say_whether_it_is_capable_of_transparency() {
        let base = DecodedWorldTexture {
            hash: 0x1234_5678,
            name: "TEST".into(),
            width: 4,
            height: 4,
            format: WorldTexFormat::Dxt1,
            rgba: Vec::new(),
            compressed: None,
            paletted: None,
            blend: 0,
            alpha_test: 0,
        };

        // Compressed answers first, and it answers for itself rather than for
        // whatever happens to be sitting in `rgba`.
        let opaque_block = CompressedWorldTexture {
            format: WorldTexFormat::Dxt3,
            mip_levels: 1,
            payload: vec![0xff; 16],
        };
        let mut masked_block = opaque_block.clone();
        masked_block.payload[3] = 0x0f;

        let compressed_opaque = DecodedWorldTexture {
            compressed: Some(opaque_block),
            rgba: vec![0u8, 0, 0, 0x00].repeat(4),
            ..base.clone()
        };
        assert!(
            !compressed_opaque.carries_transparency(),
            "an opaque DXT3 payload is what the GPU samples, not the RGBA copy"
        );

        let compressed_masked = DecodedWorldTexture {
            compressed: Some(masked_block),
            ..base.clone()
        };
        assert!(compressed_masked.carries_transparency());

        // Paletted uploads keep their palette, so the palette decides.
        let paletted_opaque = DecodedWorldTexture {
            paletted: Some(PalettedWorldTexture {
                mip_levels: 1,
                indices: vec![0; 16],
                palette_rgba: vec![0x40, 0x50, 0x60, 0xff].repeat(256),
                reflectivity: None,
            }),
            ..base.clone()
        };
        assert!(!paletted_opaque.carries_transparency());

        let mut translucent_palette = paletted_opaque;
        if let Some(paletted) = translucent_palette.paletted.as_mut() {
            paletted.palette_rgba[7] = 0x00;
        }
        assert!(translucent_palette.carries_transparency());

        // And with neither, the decoded texels are all that is left.
        let rgba_opaque = DecodedWorldTexture {
            rgba: vec![0x10, 0x20, 0x30, 0xff].repeat(16),
            ..base.clone()
        };
        assert!(!rgba_opaque.carries_transparency());

        let mut rgba_cut = rgba_opaque;
        rgba_cut.rgba[3] = 0x00;
        assert!(rgba_cut.carries_transparency());
    }

    /// The discriminator the cutout classification now turns on. Measured over
    /// Bayview the two populations are unambiguous: every promoted texture is
    /// DXT1 punch-through (`ARC_SCAFFOLDING`, `ARC_BRIDGESUPPORT`,
    /// `OBJ_ORNGEWREFNCE`, `ARC_WOOD_BARRIER_PUNCHT`), and every DXT3 with a
    /// continuous channel stays opaque (`ARC_FACTORYBRICK_01`,
    /// `TRN_WATERFALL_A`, `ARC_IP_LIT_WINDOWS_GH`). A brick wall must not
    /// become see-through again, which is what v29 spent a build on.
    #[test]
    fn a_cut_out_mask_and_a_material_channel_are_told_apart() {
        let base = DecodedWorldTexture {
            hash: 0x1234_5678,
            name: "TEST".into(),
            width: 4,
            height: 4,
            format: WorldTexFormat::Dxt3,
            rgba: Vec::new(),
            compressed: None,
            paletted: None,
            blend: 0,
            alpha_test: 0,
        };
        let dxt3 = |alpha_nibbles: [u8; 8]| {
            let mut payload = vec![0u8; 16];
            payload[..8].copy_from_slice(&alpha_nibbles);
            DecodedWorldTexture {
                compressed: Some(CompressedWorldTexture {
                    format: WorldTexFormat::Dxt3,
                    mip_levels: 1,
                    payload,
                }),
                ..base.clone()
            }
        };

        // Every texel clear or solid: an outline.
        assert_eq!(
            dxt3([0x00, 0xff, 0x00, 0xff, 0xff, 0x00, 0xff, 0x00]).alpha_shape(),
            TextureAlphaShape::PunchThrough
        );
        // Intermediate values across the block: a material channel.
        assert_eq!(
            dxt3([0x48, 0x7b, 0x39, 0xc6, 0x5a, 0xa5, 0x8c, 0x63]).alpha_shape(),
            TextureAlphaShape::Continuous
        );
        // Nothing below full opacity at all.
        assert_eq!(dxt3([0xff; 8]).alpha_shape(), TextureAlphaShape::Opaque);

        // A single stray mid value in an otherwise binary mask must not flip
        // it: the threshold is a share, not a veto. One nibble of 128 here is
        // 1 in 16, which is inside the 5% slack only if the rest are extreme.
        let mut mostly_binary = [0x00u8; 8];
        mostly_binary[0] = 0x8f;
        assert_eq!(
            dxt3(mostly_binary).alpha_shape(),
            TextureAlphaShape::Continuous,
            "1 in 16 is 6.25%, which is outside the 5% slack"
        );

        // BC1 alpha is one bit, so the question never arises.
        let dxt1_cut = DecodedWorldTexture {
            format: WorldTexFormat::Dxt1,
            compressed: Some(CompressedWorldTexture {
                format: WorldTexFormat::Dxt1,
                mip_levels: 1,
                // colour0 <= colour1 selects the three-colour mode, and
                // selector 3 is the transparent entry.
                payload: vec![0x00, 0x00, 0x01, 0x00, 0xff, 0xff, 0xff, 0xff],
            }),
            ..base.clone()
        };
        assert_eq!(dxt1_cut.alpha_shape(), TextureAlphaShape::PunchThrough);
    }

    #[test]
    fn deferred_dxt1_can_recover_an_rgba_fallback() {
        let texture = DecodedWorldTexture {
            hash: 0x1234_5678,
            name: "TEST".into(),
            width: 4,
            height: 4,
            format: WorldTexFormat::Dxt1,
            rgba: Vec::new(),
            compressed: Some(CompressedWorldTexture {
                format: WorldTexFormat::Dxt1,
                mip_levels: 1,
                payload: vec![0x00, 0xF8, 0xE0, 0x07, 0, 0, 0, 0],
            }),
            paletted: None,
            blend: 0,
            alpha_test: 0,
        };

        let rgba = texture.rgba_for_upload().expect("fallback decode");
        assert_eq!(rgba.len(), 4 * 4 * 4);
    }

    #[test]
    fn deferred_dxt3_and_dxt5_can_recover_rgba_fallbacks() {
        for format in [WorldTexFormat::Dxt3, WorldTexFormat::Dxt5] {
            let texture = DecodedWorldTexture {
                hash: 0x1234_5678,
                name: "TEST".into(),
                width: 4,
                height: 4,
                format,
                rgba: Vec::new(),
                compressed: Some(CompressedWorldTexture {
                    format,
                    mip_levels: 1,
                    payload: vec![0; 16],
                }),
                paletted: None,
                blend: 0,
                alpha_test: 0,
            };

            let rgba = texture.rgba_for_upload().expect("fallback decode");
            assert_eq!(rgba.len(), 4 * 4 * 4);
        }
    }
}
