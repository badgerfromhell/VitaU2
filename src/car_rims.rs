//! Rims and spinners (item 18, `tools/research-run46-51/SHOPS2.md` 7): the
//! Body shop's Rims row, the Car Specialties shop's Spinners, and what
//! fitting one puts on the car.
//!
//! **The catalogue** is the parts database's rims (owner `WHEELS`, slot 28,
//! car slot 29): one part per style and size, keyed `<BRAND>_STYLEnn_<rim>_
//! <tyre>`, its `BRAND_NAME` a brand's hash, `INNER_RADIUS` the rim's
//! diameter in inches and `OUTER_RADIUS` the tyre's class. A car is shown the
//! parts whose class is its record's `+0xDC` (`0x539B70`), which is every
//! style in the car's three sizes, `+0xDD` to `+0xDE` (16 to 18 inches on the
//! 240SX); the screens group them by display name into styles
//! (`0x55F340`), the icon row, with the sizes as the mini column
//! (`UI_Rims_Browser`). The brands are the rows `0x546520` builds, one list
//! for cars and one for the three SUVs (`+0x88A`); the spinners are the brand
//! `SPINNER` alone, sold by the Car Specialties shop (`0x560D30`).
//!
//! **The model** is the rim's own solid in `CARS/WHEELS/GEOMETRY_<BRAND>.BIN`,
//! a whole wheel with its tyre, 0.184 m wide, which is the width the
//! executable holds for a stock wheel (`0x8026C4`); with an aftermarket rim
//! `0x61FE10` takes the record's own tyre width at `+0x134` per wheel
//! instead, so the rim is stretched across to it (the stretch is inferred
//! from the two widths agreeing). Its `MARKER_BRAKE` seats the car's brake.
//! It binds one texture, `<TEXTURE_NAME>_WHEEL` in `CARS/WHEELS/TEXTURES.BIN`
//! (`0x5E7E50`'s table, `0x6343A0`), painted through `_WHEEL_INNER_MASK`
//! into `DUMMY_WHEEL<n>` (`0x61DE90` with paint slot `0x49`,
//! `car_vinyls::paint_through_mask`). A spinner rim carries a second
//! model, `<rim>_SPIN_`, textured with its `SPINNER_TEXTURE` painted through
//! its `_MASK` into `DUMMY_SPINNER<n>` (`0x61E040`, slot `0x4A`), which the
//! renderer `0x620AE0` draws on the rim's own placement when the rim's part
//! has that second model (`0x6274CE`), turned by its own angle: in the game
//! the lag [`Spinner`] keeps per wheel (`0x5ECAC0`, `0x5EC7F0`), in the
//! front end the one counter [`FrontEndSpin`] (`0x630DE0`). No rim in the
//! database carries the `SPINNEROFFSET` attribute `0x61FE10` reads, so the
//! spinner sits where it is modelled.
//!
//! **The front wheels' camber** ([`front_camber_units`], N75): the Pro
//! suspension's camber kit and the Extreme's coil-overs tilt the front rims,
//! spinners and brakes, tops inward, at the nearer levels of detail
//! (`0x6270A2..0x627102`); the light renderer, traffic's, does not.
//!
//! The brand bundles run to 11.7 MB (the spinners' 1,438 solids), a block
//! the device's heap refuses once it is in pieces: run 0449 read no spinner,
//! and every one tried on left the car on its stock wheels. So neither they
//! nor the 3.8 MB texture pack is read whole: [`Bundle`] keeps a bundle's own
//! table of its solids (`0x00134004`) and [`WheelPack`] the pack's
//! directory, and each reads one solid or one texture at a time.

use std::f32::consts::TAU;
use std::io::{Error, ErrorKind, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use crate::car_parts_db::{attr, bstring_hash, Part, PartsDatabase};

/// A stock wheel's width, which a rim is modelled at (`0x8026C4`).
pub const MODEL_WIDTH: f32 = 0.184;

/// The database's car slot for the front wheel, which prices a rim
/// (`0x514280(0x1D, part)`), and the rear's, which takes the same part.
pub const CAR_SLOT_FRONT: u16 = 29;
pub const CAR_SLOT_REAR: u16 = 30;

/// The brand the Car Specialties shop sells, the spinners.
pub const SPINNER_BRAND: &str = "SPINNER";

/// The stock row's brand (`0x546520`'s last row, `0x3B83203`).
pub const STOCK_BRAND: &str = "STOCK";

/// The stock row's label (`0x310BF423`, pushed to `0x5463B0` at
/// `0x546764`).
pub const STOCK_LABEL: &str = "RIMS_BRAND_STOCK";

/// A car on its stock rims, by the Stock row's label where a fitted rim
/// shows its name: nothing where a file lacks it.
pub fn stock_label(strings: &crate::language::Strings) -> String {
    strings.label(STOCK_LABEL).unwrap_or_default().to_string()
}

/// One of the brand screen's rows (`0x546520`): the brand, its icon in
/// `FrontB.lzc` by hash (some names are clipped in the pack) and its label,
/// the icon option's (`0x5463B0` to `0x53A6C0`, kept at `+0x2C`): nothing
/// where a file lacks it, as the original leaves the package's own text.
/// Every file holds the 24.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BrandRow {
    /// The brand as `BRAND_NAME` hashes it, and as its bundle is named.
    pub brand: &'static str,
    pub icon: u32,
    pub label: &'static str,
}

const fn row(brand: &'static str, icon: u32, label: &'static str) -> BrandRow {
    BrandRow { brand, icon, label }
}

/// The rows for a car, in `0x546520`'s order; Stock last.
pub const CAR_BRANDS: [BrandRow; 16] = [
    row("5ZIGEN", 0xF751_28B1, "RIMS_BRAND_5ZIGEN"),
    row("AVUS", 0x20ED_AD1E, "RIMS_BRAND_AVUS"),
    row("BBS", 0xF224_AB29, "RIMS_BRAND_BBS"),
    row("ENKEI", 0x0E38_DE9E, "RIMS_BRAND_ENKEI"),
    row("GIANELLE", 0xBE39_9DF3, "RIMS_BRAND_GIANELLE"),
    row("KONIG", 0x0EA6_0B4A, "RIMS_BRAND_KONIG"),
    row("LEXANI", 0xE50D_0313, "RIMS_BRAND_LEXANI"),
    row("LOWENHART", 0x9A00_EB73, "RIMS_BRAND_LOWENHART"),
    row("MOMO", 0x36C0_4F4A, "RIMS_BRAND_MOMO"),
    row("OZ", 0x6C2F_A9DB, "RIMS_BRAND_OZ"),
    row("NFSU", 0x3F85_C14D, "RIMS_BRAND_NFSU"),
    row("RACINGHART", 0x27EB_D095, "RIMS_BRAND_RACINGHART"),
    row("ROTA", 0x20F6_E195, "RIMS_BRAND_ROTA"),
    row("VOLK", 0x20F9_121B, "RIMS_BRAND_VOLK"),
    row("WORK", 0x20F9_9F42, "RIMS_BRAND_WORK"),
    row(STOCK_BRAND, 0x0F39_90B6, STOCK_LABEL),
];

/// The rows for the three SUVs (the record's `+0x88A` set).
pub const SUV_BRANDS: [BrandRow; 10] = [
    row("DONZ", 0x20EF_339A, "RIMS_BRAND_DONZ"),
    row("FOXX", 0x20F0_4DA4, "RIMS_BRAND_FOXX"),
    row("GIANELLE", 0xBE39_9DF3, "RIMS_BRAND_GIANELLE"),
    row("GIOVANNA", 0x9F4D_4412, "RIMS_BRAND_GIOVANNA"),
    row("KAIZER", 0x28DE_92C5, "RIMS_BRAND_KAIZER"),
    row("OZ", 0x6C2F_A9DB, "RIMS_BRAND_OZ"),
    row("NFSU", 0x3F85_C14D, "RIMS_BRAND_NFSU"),
    row("DAVIN", 0x8B71_EBF0, "RIMS_BRAND_STREETSPIN"),
    row("WELDWHEEL", 0xF6CA_43BE, "RIMS_BRAND_WELD_RACING"),
    row(STOCK_BRAND, 0x0F39_90B6, STOCK_LABEL),
];

/// The brand rows for a car; `suv` is its record's `+0x88A`.
pub fn brands(suv: bool) -> &'static [BrandRow] {
    if suv {
        &SUV_BRANDS
    } else {
        &CAR_BRANDS
    }
}

/// Every brand a rim can name, for its bundle's file name.
pub const ALL_BRANDS: [&str; 24] = [
    "5ZIGEN",
    "ADVAN",
    "AVUS",
    "BBS",
    "DAVIN",
    "DONZ",
    "ENKEI",
    "FOXX",
    "GIANELLE",
    "GIOVANNA",
    "KAIZER",
    "KONIG",
    "LEXANI",
    "LOWENHART",
    "MOMO",
    "NFSU",
    "OASIS",
    "OZ",
    "RACINGHART",
    "ROTA",
    "SPINNER",
    "VOLK",
    "WELDWHEEL",
    "WORK",
];

/// One rim: a style in one size.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rim {
    /// The part's hash, which the car's slots 29 and 30 store.
    pub hash: u32,
    /// Its brand, as its bundle is named.
    pub brand: &'static str,
    /// The display name, `FN01R-C`.
    pub name: String,
    /// The rim's diameter, inches (`INNER_RADIUS`).
    pub size: u8,
    /// 1 to 3, 4 unique.
    pub level: u8,
    /// `TEXTURE_NAME`, the hash its textures' names continue from.
    pub texture_name: u32,
    /// `SPINNER_TEXTURE`, on a spinner.
    pub spinner_texture: Option<u32>,
    /// The rim's four levels of detail, by full-name hash, 0 for none.
    pub model: [u32; 4],
    /// The spinner's, likewise; all 0 on a rim that does not spin.
    pub spinner: [u32; 4],
}

impl Rim {
    pub fn is_spinner(&self) -> bool {
        self.spinner_texture.is_some()
    }

    /// Its shop item (`0x501920`): 13, and 33 for a spinner.
    pub fn shop_item(&self) -> u32 {
        if self.is_spinner() {
            33
        } else {
            crate::shop_prices::item::RIMS
        }
    }

    /// The texture the rim binds, `<TEXTURE_NAME>_WHEEL`.
    pub fn wheel_texture(&self) -> u32 {
        continue_hash(self.texture_name, "_WHEEL")
    }

    /// `name size"`, as the browser's name line prints it (`0x547330`).
    pub fn label(&self) -> String {
        format!("{} {}\"", self.name, self.size)
    }
}

/// One style: its sizes, smallest first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Style {
    pub name: String,
    pub rims: Vec<Rim>,
}

/// `bStringHash` carried on from a name's hash (`0x43DB80`): the hash of the
/// name with `suffix` appended.
pub fn continue_hash(seed: u32, suffix: &str) -> u32 {
    suffix.bytes().fold(seed, |hash, byte| {
        hash.wrapping_mul(33).wrapping_add(u32::from(byte))
    })
}

fn brand_named(hash: u32) -> Option<&'static str> {
    ALL_BRANDS
        .iter()
        .copied()
        .find(|brand| bstring_hash(brand) == hash)
}

/// A rim part as a [`Rim`], when it is one: a brand's, whatever its kind
/// (the NFSU rims are kind 0, and `0x55F340` tests the slot alone).
fn rim_of(db: &PartsDatabase, part: &Part) -> Option<Rim> {
    let brand = brand_named(db.attribute(part, attr::BRAND_NAME)?)?;
    let lods = |secondary: bool| {
        let mut out = [0u32; 4];
        for (lod, hash) in out.iter_mut().enumerate() {
            *hash = db.lod_hash(part, brand, secondary, lod).unwrap_or(0);
        }
        out
    };
    Some(Rim {
        hash: part.hash,
        brand,
        name: db.name(part).to_string(),
        size: db.attribute(part, attr::INNER_RADIUS)? as u8,
        level: part.level(),
        texture_name: db.attribute(part, attr::TEXTURE_NAME)?,
        spinner_texture: db.attribute(part, attr::SPINNER_TEXTURE),
        model: lods(false),
        spinner: lods(true),
    })
}

/// The styles of `brand` a car of tyre class `class` is shown (`0x55F340`:
/// its parts of that brand and class, grouped by display name in the
/// database's order), each with its sizes.
pub fn styles(db: &PartsDatabase, brand: &str, class: u8) -> Vec<Style> {
    let want = bstring_hash(brand);
    let mut out: Vec<Style> = Vec::new();
    for part in db.in_slot(crate::car_parts_db::slot::FRONT_WHEEL) {
        if db.attribute(part, attr::BRAND_NAME) != Some(want)
            || db.attribute(part, attr::OUTER_RADIUS) != Some(u32::from(class))
        {
            continue;
        }
        let Some(rim) = rim_of(db, part) else {
            continue;
        };
        match out.last_mut() {
            Some(style) if style.name == rim.name => style.rims.push(rim),
            _ => out.push(Style {
                name: rim.name.clone(),
                rims: vec![rim],
            }),
        }
    }
    for style in &mut out {
        style.rims.sort_by_key(|rim| rim.size);
    }
    out
}

/// A brand screen's row locked (`0x5463B0`'s `+0x22`): none of the brand's
/// rims in the car's size offered (`0x539B70`); Stock never. Accept on it
/// only sounds WRONG (`0x55F080` through `0x543D40`).
pub fn brand_locked(brand: &str, offered_styles: usize) -> bool {
    brand != STOCK_BRAND && offered_styles == 0
}

/// Where a brand's styles open (`0x55F340` selects the fitted rim's row):
/// the fitted rim's style and size when it is one of `styles`, else the
/// first style at its largest size. `(style, size)` indices.
pub fn cursor(styles: &[Style], fitted: Option<u32>) -> (usize, usize) {
    for (at, style) in styles.iter().enumerate() {
        if let Some(size) = style.rims.iter().position(|rim| Some(rim.hash) == fitted) {
            return (at, size);
        }
    }
    (
        0,
        styles
            .first()
            .map_or(0, |style| style.rims.len().saturating_sub(1)),
    )
}

/// The rim a part hash names, for a save or a customisation slot.
pub fn find(db: &PartsDatabase, hash: u32) -> Option<Rim> {
    rim_of(db, db.find(hash)?)
}

/// The geometry's root chunk, its list of solids and that list's table: a
/// row a solid, 24 bytes, the full name's hash, the solid chunk's place in
/// the file, its size with its own header, the same size again (compressed
/// files differ there; no wheel's does) and two zeroes.
const CHUNK_ROOT: u32 = 0x8013_4000;
const CHUNK_SOLID_LIST: u32 = 0x8013_4001;
const CHUNK_SOLID_TABLE: u32 = 0x0013_4004;
const SOLID_ROW_BYTES: usize = 24;
/// A texture pack's root, its header list and its descriptors.
const CHUNK_PACK: u32 = 0xB330_0000;
const CHUNK_PACK_HEADERS: u32 = 0xB331_0000;
const CHUNK_PACK_DESCRIPTORS: u32 = 0x3331_0003;

fn le_u32(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn malformed(what: &str) -> Error {
    Error::new(ErrorKind::InvalidData, what.to_string())
}

/// `size` bytes of `file` from `at`, after `lead` bytes of the caller's, or
/// an error where the heap has no room for them.
fn read_span<F: Read + Seek>(
    file: &mut F,
    at: u64,
    size: usize,
    lead: &[u8],
) -> std::io::Result<Vec<u8>> {
    let mut out = Vec::new();
    out.try_reserve_exact(lead.len() + size).map_err(|_| {
        Error::new(
            ErrorKind::OutOfMemory,
            format!("no room in memory for {size} bytes"),
        )
    })?;
    out.extend_from_slice(lead);
    out.resize(lead.len() + size, 0);
    file.seek(SeekFrom::Start(at))?;
    file.read_exact(&mut out[lead.len()..])?;
    Ok(out)
}

/// Where the last chunk of `path` is, each the child of the one before:
/// its payload's place and size, read a chunk header at a time.
fn chunk_at<F: Read + Seek>(file: &mut F, path: &[u32]) -> std::io::Result<(u64, usize)> {
    let mut at = 0u64;
    let mut end = file.seek(SeekFrom::End(0))?;
    let mut found = None;
    for &wanted in path {
        found = None;
        while at + 8 <= end {
            let mut header = [0u8; 8];
            file.seek(SeekFrom::Start(at))?;
            file.read_exact(&mut header)?;
            let id = le_u32(&header, 0).unwrap_or(0);
            let size = u64::from(le_u32(&header, 4).unwrap_or(0));
            if at + 8 + size > end {
                break;
            }
            if id == wanted {
                found = Some((at + 8, size as usize));
                break;
            }
            at += 8 + size;
        }
        let (payload, size) = found.ok_or_else(|| malformed("a chunk is missing"))?;
        at = payload;
        end = payload + size as u64;
    }
    found.ok_or_else(|| malformed("no chunk asked for"))
}

/// A brand's `CARS/WHEELS/GEOMETRY_<BRAND>.BIN`, read a solid at a time: the
/// file's own table of them is what is kept, 17 KB for the spinners.
#[derive(Clone, Debug)]
pub struct Bundle {
    pub brand: &'static str,
    path: PathBuf,
    /// Each solid's hash, place and size, in the hash's order.
    rows: Vec<(u32, u32, u32)>,
}

impl Bundle {
    /// Reads the brand's table out of the wheels' folder.
    pub fn open(wheels: &Path, brand: &'static str) -> std::io::Result<Self> {
        let path = wheels.join(format!("GEOMETRY_{brand}.BIN"));
        let mut file = std::fs::File::open(&path)?;
        let (at, size) = chunk_at(
            &mut file,
            &[CHUNK_ROOT, CHUNK_SOLID_LIST, CHUNK_SOLID_TABLE],
        )?;
        let table = read_span(&mut file, at, size, &[])?;
        let mut rows = table
            .chunks_exact(SOLID_ROW_BYTES)
            .filter_map(|row| Some((le_u32(row, 0)?, le_u32(row, 4)?, le_u32(row, 8)?)))
            .collect::<Vec<_>>();
        rows.sort_unstable();
        Ok(Self { brand, path, rows })
    }

    /// Whether the brand has the solid.
    pub fn holds(&self, hash: u32) -> bool {
        self.row(hash).is_some()
    }

    fn row(&self, hash: u32) -> Option<(u32, u32)> {
        let at = self.rows.partition_point(|row| row.0 < hash);
        self.rows
            .get(at)
            .filter(|row| row.0 == hash)
            .map(|row| (row.1, row.2))
    }

    /// The solid of `hash` as a geometry bundle of its own: the root chunk
    /// around its chunk, which `gizmo_nfs::parse_geometry` and
    /// `car_markers::parse_markers` read as they read a whole file.
    pub fn solid(&self, hash: u32) -> std::io::Result<Vec<u8>> {
        let (at, size) = self
            .row(hash)
            .ok_or_else(|| Error::new(ErrorKind::NotFound, format!("no solid {hash:08X}")))?;
        let mut lead = [0u8; 8];
        lead[..4].copy_from_slice(&CHUNK_ROOT.to_le_bytes());
        lead[4..].copy_from_slice(&size.to_le_bytes());
        let mut file = std::fs::File::open(&self.path)?;
        read_span(&mut file, u64::from(at), size as usize, &lead)
    }

    /// The first of a part's levels of detail the brand has, by its hash.
    pub fn best_lod(&self, lods: &[u32; 4]) -> Option<u32> {
        lods.iter()
            .copied()
            .find(|&hash| hash != 0 && self.holds(hash))
    }

    /// What it keeps, in bytes.
    pub fn kept_bytes(&self) -> usize {
        std::mem::size_of_val(self.rows.as_slice())
    }
}

/// `CARS/WHEELS/TEXTURES.BIN`, read a texture at a time: its directory is
/// what is kept.
#[derive(Clone, Debug)]
pub struct WheelPack {
    path: PathBuf,
    pub directory: Vec<gizmo_nfs::TpkEntry>,
}

impl WheelPack {
    /// Reads the pack's directory out of the wheels' folder.
    pub fn open(wheels: &Path) -> std::io::Result<Self> {
        let path = wheels.join("TEXTURES.BIN");
        let mut file = std::fs::File::open(&path)?;
        let (at, size) = chunk_at(
            &mut file,
            &[CHUNK_PACK, CHUNK_PACK_HEADERS, CHUNK_PACK_DESCRIPTORS],
        )?;
        // The descriptors' chunk alone, which the pack reader takes as it
        // takes one inside a whole file.
        let chunk = read_span(&mut file, at - 8, size + 8, &[])?;
        let directory =
            gizmo_nfs::Tpk::directory(&chunk).map_err(|error| malformed(&error.to_string()))?;
        Ok(Self { path, directory })
    }

    /// An entry's compressed bytes, with the entry placed at their start,
    /// which is what decoding it takes.
    pub fn read(
        &self,
        entry: &gizmo_nfs::TpkEntry,
    ) -> std::io::Result<(Vec<u8>, gizmo_nfs::TpkEntry)> {
        let mut file = std::fs::File::open(&self.path)?;
        let at = u64::from(entry.abs_offset);
        let bytes = read_span(&mut file, at, entry.size as usize, &[])?;
        let mut alone = *entry;
        alone.abs_offset = 0;
        Ok((bytes, alone))
    }

    /// What it keeps, in bytes.
    pub fn kept_bytes(&self) -> usize {
        std::mem::size_of_val(self.directory.as_slice())
    }
}

/// A spinner's own turn in the game (`0x5ECAC0`, N75): its speed `s`
/// (render object `+0x4F8 + 4k`) follows its wheel's angular speed `w`
/// (`CarState +0x2F0`) with a first-order lag, `s += (w - s) x 0.0035 /
/// 0.0225 x dt`, a time constant of 6.43 s the same both ways, and its angle
/// `th` (`+0x4E8 + 4k`) turns by the new speed, `th += s x dt`. So it trails
/// its rim as the car speeds up and runs on after the wheel stops. The car's
/// update `0x6012B0` runs it for every car every step; nothing else writes
/// either, so a reset or a teleport (`0x5F52C0` sets `w` alone) leaves them.
/// `0x5EC7F0` builds its matrix as `0x5921B0` builds the tyre's, with `th`
/// for the wheel's roll.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spinner {
    /// Its turn, radians, as the wheel's roll counts: `th`.
    pub angle: f32,
    /// Radians a second: `s`.
    pub speed: f32,
}

impl Spinner {
    /// The lag's rate over its divisor (`0x7A5658`, `0x7A5654`), 0.15556 a
    /// second.
    pub const RATE: f32 = 0.0035;
    pub const DIVISOR: f32 = 0.0225;

    /// One step of `dt` seconds: `wheel_speed` is the wheel's angular speed,
    /// radians a second, in `f32` as the original's stores.
    pub fn step(&mut self, wheel_speed: f32, dt: f32) {
        let k = 1.0 / Self::DIVISOR;
        self.speed = (wheel_speed - self.speed) * Self::RATE * k * dt + self.speed;
        // Wrapped (ours): the original never wraps `th` and draws
        // `trunc(th x 10430.378) & 0xFFFF` (`0x78423C`), the same picture
        // until `|th|` passes 2^31 / 10430.378 = 205,887 rad, about 36
        // minutes at 95 rad/s, where `_ftol` saturates and its spinner stands
        // at 0.
        self.angle = (self.speed * dt + self.angle).rem_euclid(TAU);
    }
}

/// The front end's spinners (`0x630DE0`, N75): its cars keep no spinner of
/// their own, so each wheel's spinner is its tyre's matrix turned further by
/// one global `D` (`0x8A44F8`, degrees) as the 16-bit angle `trunc(trunc(D x
/// 65536) / 360)`. `D` grows by 0.5 degree (`0x7A667C`) after each car a
/// pass draws, held while a photo shoot or a cover runs (`0x510C30`, the
/// scene `0x838578`), and loses 360 once past 360 (`0x78450C`). It counts
/// passes, not time: the floor's mirror pass draws the car before the main
/// one (`0x5CAAD0`), so a shop with its reflection turns its spinners 1
/// degree a frame and 0.5 without, every car's in step.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FrontEndSpin {
    /// `D`, degrees.
    pub degrees: f32,
}

impl FrontEndSpin {
    /// What a car drawn adds, and the wrap (`0x7A667C`, `0x78450C`).
    pub const STEP_DEGREES: f32 = 0.5;
    pub const FULL_DEGREES: f32 = 360.0;

    /// The 16-bit angle `0x630F39..0x630F5D` hands `0x5BADA0`.
    pub fn units(&self) -> i32 {
        ((f64::from(self.degrees) * 65536.0) as i32) / 360
    }

    /// The same angle in radians, which the spinner's turn adds to the
    /// wheel's own roll.
    pub fn turn(&self) -> f32 {
        self.units() as f32 * TAU / 65536.0
    }

    /// A car drawn by a pass (`0x6311AA..0x6311DE`); `shoot` is a photo
    /// shoot or a cover running.
    pub fn car_drawn(&mut self, shoot: bool) {
        if shoot {
            return;
        }
        self.degrees += Self::STEP_DEGREES;
        if self.degrees > Self::FULL_DEGREES {
            self.degrees -= Self::FULL_DEGREES;
        }
    }

    /// The counter as the next car drawn will find it.
    pub fn after_car(mut self, shoot: bool) -> Self {
        self.car_drawn(shoot);
        self
    }
}

/// The performance parts that tilt the front wheels (`0x59A420` reads ride
/// `+0x363` and `+0x364`, the fitted-part bytes `+0x340 + id`):
/// `PERF_PART_SU_COIL_OVER_SUSPENSION_SYSTEM`, which the Extreme suspension
/// package fits, and `PERF_PART_SU_CAMBER_KIT`, the Pro's (`0x803570`).
pub const COIL_OVER_PART: usize = 35;
pub const CAMBER_KIT_PART: usize = 36;

/// The farthest level of detail the camber is drawn at: the body's level
/// above 1 leaves it 0 (`0x627090`).
pub const CAMBER_LEVELS_UP_TO: i32 = 1;

/// The front wheels' camber, 16-bit angle units (`0x6270A2..0x627102`): `v`
/// is 0.5 for each of the two parts fitted (`0x59A420`) and the angle
/// `trunc(trunc(7 x v x 65536) / 360)` (`0x7A6754`, `0x784238`, the
/// `0xB60B60B7` division), 637 (3.5 degrees) with one and 1274 with both, so
/// Stock and Street give 0, Pro 637 and Extreme 1274; 0 for a car drawn at
/// `level` above 1. `parts` are the car's fitted performance parts by id
/// (`car_upgrades`). The debug value `0x7A6750` that would stand in for `v`
/// is 0 in `.rdata`, so that branch and the front wheels' drop `0x7A6758 x
/// 0x7A6750` never run.
pub fn front_camber_units(parts: &[bool], level: i32) -> i32 {
    if level > CAMBER_LEVELS_UP_TO {
        return 0;
    }
    let fitted = |id: usize| parts.get(id).copied().unwrap_or(false);
    let mut v = 0.0f32;
    if fitted(CAMBER_KIT_PART) {
        v = 0.5;
    }
    if fitted(COIL_OVER_PART) {
        v += 0.5;
    }
    ((7.0 * f64::from(v) * 65536.0) as i32) / 360
}

/// A wheel's share of `units`: `+units` the front left (wheel 0), `-units`
/// the front right (`neg ecx`, `0x6295F2`, `0x62A0DB`, `0x62EB91`), none at
/// the rear.
pub fn wheel_camber(units: i32, wheel: usize) -> i32 {
    match wheel {
        0 => units,
        1 => -units,
        _ => 0,
    }
}

/// `point`, in the car's frame, turned about the car's forward axis through
/// `pivot` by `units`: the tyre's, spinner's and brake's matrices with their
/// translation taken out, post-multiplied by `0x5BACF0`'s `RotX` (rows
/// `[1,0,0]`, `[0,c,s]`, `[0,-s,c]`, `0x43C370` the cosine and `0x43C2B0`
/// the sine) and their translation put back, so `pivot` is the tyre
/// matrix's origin, the record's wheel centre (`0x5921B0`). With wheel 0 on
/// `+y`, `+units` takes its top toward the car's middle, as `-units` does
/// wheel 1's: negative camber.
pub fn cambered(point: [f32; 3], pivot: [f32; 3], units: i32) -> [f32; 3] {
    if units == 0 {
        return point;
    }
    let (sin, cos) = (units as f32 * TAU / 65536.0).sin_cos();
    let y = point[1] - pivot[1];
    let z = point[2] - pivot[2];
    [
        point[0],
        pivot[1] + y * cos - z * sin,
        pivot[2] + y * sin + z * cos,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A read the heap has no room for is refused in words the car's build
    /// knows, so the rim is owed and not left stock (`rebuild_player_model`).
    #[test]
    fn a_read_with_no_room_is_known_as_one() {
        let mut empty = std::io::Cursor::new(Vec::new());
        let refused = read_span(&mut empty, 0, isize::MAX as usize, &[]).unwrap_err();
        assert!(crate::stream_errors::is_allocation_failure(
            &refused.to_string()
        ));
        let short = read_span(&mut empty, 0, 8, &[]).unwrap_err();
        assert!(!crate::stream_errors::is_allocation_failure(
            &short.to_string()
        ));
    }

    fn globalb() -> Option<Vec<u8>> {
        std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN").ok()
    }

    /// Every brand row names a brand the database holds, and every icon is in
    /// the front end's pack by hash (`rimprobe` and the shop's load).
    /// `0x5463B0`: a brand with nothing offered locks, Stock never.
    #[test]
    fn a_brand_with_nothing_offered_locks() {
        assert!(brand_locked("AVUS", 0));
        assert!(!brand_locked("AVUS", 1));
        assert!(!brand_locked(STOCK_BRAND, 0));
    }

    #[test]
    fn the_brand_rows_are_the_databases_brands() {
        let Some(bytes) = globalb() else {
            return;
        };
        let db = PartsDatabase::parse(&bytes).expect("parts database");
        for row in CAR_BRANDS.iter().chain(&SUV_BRANDS) {
            if row.brand == STOCK_BRAND {
                assert_eq!(bstring_hash(STOCK_BRAND), 0x03B8_3203);
                continue;
            }
            assert!(
                (15..=40).any(|class| !styles(&db, row.brand, class).is_empty()),
                "{}",
                row.brand
            );
        }
    }

    /// The 240SX (class 24) is shown 102 styles over its 15 brands and the
    /// spinners, each in 16, 17 and 18 inches; the Hummer (class 34) one size.
    #[test]
    fn a_class_shows_every_style_in_its_three_sizes() {
        let Some(bytes) = globalb() else {
            return;
        };
        let db = PartsDatabase::parse(&bytes).expect("parts database");
        let bbs = styles(&db, "BBS", 24);
        assert!(!bbs.is_empty());
        for style in &bbs {
            let sizes: Vec<u8> = style.rims.iter().map(|rim| rim.size).collect();
            assert_eq!(sizes, vec![16, 17, 18], "{}", style.name);
        }
        let first = &styles(&db, "5ZIGEN", 24)[0];
        assert_eq!(first.name, "FN01R-C");
        let rim = first.rims.last().unwrap();
        assert_eq!(rim.hash, bstring_hash("5ZIGEN_STYLE01_18_24"));
        assert_eq!(rim.model[0], bstring_hash("5ZIGEN_STYLE01_18_24_A"));
        assert_eq!(rim.wheel_texture(), 0x733A_E956);
        assert_eq!(rim.label(), "FN01R-C 18\"");
        let spinners = styles(&db, SPINNER_BRAND, 24);
        assert_eq!(spinners.len(), 15);
        let spinner = &spinners[0].rims[2];
        assert!(spinner.is_spinner());
        assert_eq!(spinner.shop_item(), 33);
        assert_eq!(
            spinner.spinner[0],
            bstring_hash("SPINNER_STYLE01_18_24_SPIN_A")
        );
        for style in styles(&db, "DONZ", 34) {
            assert_eq!(style.rims.len(), 1);
            assert_eq!(style.rims[0].size, 26);
        }
        // Items 13 and 33 are priced by level (BODYSHOP_NOS A.2).
        let prices = crate::shop_prices::Prices::parse(&bytes).expect("prices");
        let price = |rim: &Rim| prices.price(rim.shop_item(), rim.level);
        println!(
            "rim {} level {} price {}; spinner level {} price {}",
            rim.name,
            rim.level,
            price(rim),
            spinner.level,
            price(spinner)
        );
        assert!(price(rim) > 0 && price(spinner) > 0);
        // The browser opens on the fitted rim, else the first style's largest.
        assert_eq!(cursor(&bbs, None), (0, 2));
        assert_eq!(cursor(&bbs, Some(bbs[3].rims[1].hash)), (3, 1));
        assert_eq!(cursor(&[], Some(1)), (0, 0));
    }

    const WHEELS: &str = "../nfsu2/CARS/WHEELS";

    /// A solid read on its own parses as it does in the whole bundle.
    #[test]
    fn a_solid_alone_parses_as_in_its_bundle() {
        let Ok(whole) = std::fs::read(format!("{WHEELS}/GEOMETRY_5ZIGEN.BIN")) else {
            return;
        };
        let bundle = Bundle::open(Path::new(WHEELS), "5ZIGEN").expect("the table");
        let hash = bstring_hash("5ZIGEN_STYLE01_18_24_A");
        let alone = bundle.solid(hash).expect("the solid");
        let parts = gizmo_nfs::parse_geometry(&alone).expect("parse");
        assert_eq!(parts.len(), 1);
        let whole = gizmo_nfs::parse_geometry(&whole).expect("parse");
        assert_eq!(whole.len(), bundle.rows.len());
        let same = whole
            .iter()
            .find(|part| part.name == parts[0].name)
            .expect("in the bundle");
        assert_eq!(parts[0].indices, same.indices);
        assert_eq!(parts[0].positions, same.positions);
        assert_eq!(parts[0].materials.len(), same.materials.len());
        // 0.184 m across, the stock wheel's width (`0x8026C4`).
        let width = parts[0].bbox_max[1] - parts[0].bbox_min[1];
        assert!((width - MODEL_WIDTH).abs() < 0.001, "{width}");
        let markers = crate::car_markers::parse_markers(&alone);
        assert!(markers
            .iter()
            .any(|marker| marker.hash == crate::car_markers::marker_hash("MARKER_BRAKE")));
        assert!(!bundle.holds(0x1234_5678));
        assert_eq!(
            bundle.solid(0x1234_5678).unwrap_err().kind(),
            ErrorKind::NotFound
        );
    }

    /// Every rim of every brand a car or an SUV is offered, in every size:
    /// its model reads out of the brand's bundle as the solid it names with
    /// faces in it, a spinner's disc with it, and every texture either
    /// wants, and the masks they are painted through at the same size, is in
    /// the wheels' pack. No read asks for more than 256 KB: the spinners'
    /// 11.7 MB in one block is what the device refused (run 0449).
    #[test]
    fn every_rim_reads_a_part_at_a_time() {
        let Ok(globalb) = std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN") else {
            return;
        };
        let db = PartsDatabase::parse(&globalb).expect("the database");
        let pack = WheelPack::open(Path::new(WHEELS)).expect("the pack");
        let mut sizes = std::collections::BTreeMap::new();
        let mut seen = std::collections::BTreeSet::new();
        let mut spinners = 0;
        for brand in ALL_BRANDS {
            let bundle = Bundle::open(Path::new(WHEELS), brand).expect(brand);
            assert!(bundle.kept_bytes() < 20_000, "{brand}");
            assert!(bundle.rows.iter().all(|row| row.2 < 256 << 10), "{brand}");
            let rims = (0..=255u8)
                .flat_map(|class| styles(&db, brand, class))
                .flat_map(|style| style.rims);
            for rim in rims {
                if !seen.insert(rim.hash) {
                    continue;
                }
                let part = |lods: &[u32; 4]| {
                    let hash = bundle.best_lod(lods)?;
                    let alone = bundle.solid(hash).expect("the solid");
                    let part = gizmo_nfs::parse_geometry(&alone).expect("parse").remove(0);
                    // Its own header's hash, of the full name; the name is
                    // clipped.
                    assert_eq!(le_u32(&alone, 0x28), Some(hash), "{}", part.name);
                    assert!(part.triangle_count() > 0, "{}", part.name);
                    Some(part)
                };
                assert!(part(&rim.model).is_some(), "{brand} {}", rim.label());
                assert_eq!(rim.spinner_texture.is_some(), brand == SPINNER_BRAND);
                let mut wanted = vec![(
                    rim.wheel_texture(),
                    continue_hash(rim.texture_name, "_WHEEL_INNER_MASK"),
                )];
                if let Some(texture) = rim.spinner_texture {
                    assert!(part(&rim.spinner).is_some(), "{brand} {}", rim.label());
                    wanted.push((texture, continue_hash(texture, "_MASK")));
                    spinners += 1;
                }
                for (texture, mask) in wanted {
                    let mut size = |hash: u32| {
                        *sizes.entry(hash).or_insert_with(|| {
                            let entry = pack
                                .directory
                                .iter()
                                .find(|entry| entry.hash.0 == hash)
                                .unwrap_or_else(|| panic!("{brand} {} {hash:08X}", rim.label()));
                            let (bytes, alone) = pack.read(entry).expect("the texture");
                            let texture =
                                gizmo_nfs::Tpk::decode_one(&bytes, &alone).expect("decode");
                            (texture.width, texture.height)
                        })
                    };
                    assert_eq!(size(texture), size(mask), "{brand} {}", rim.label());
                }
            }
        }
        assert!(
            seen.len() > 1_000 && spinners > 200,
            "{} {spinners}",
            seen.len()
        );
    }

    /// `0x5ECAC0`'s one step (`n75_spinner.py`'s `spinner_step` and
    /// `n75_spinner_vectors.json`'s `step_vectors`): the speed follows the
    /// wheel's by 0.0035 / 0.0225 a second and the angle turns by the new
    /// speed.
    #[test]
    fn a_spinner_lags_its_wheel_as_0x5ecac0() {
        let close = |got: f32, want: f32| (got - want).abs() <= 2e-6 * want.abs().max(1.0);
        let mut spinner = Spinner::default();
        spinner.step(100.0, 1.0 / 60.0);
        assert!(close(spinner.speed, 0.259_259_25), "{spinner:?}");
        assert!(close(spinner.angle, 0.004_320_987_5), "{spinner:?}");
        let mut spinner = Spinner {
            angle: 3.0,
            speed: 95.5414,
        };
        spinner.step(0.0, 1.0 / 60.0);
        assert!(close(spinner.speed, 95.293_7), "{spinner:?}");
        assert!(close(spinner.angle, 4.588_228), "{spinner:?}");
    }

    /// The front end's counter (`0x630DE0`, `n75_spinner_vectors.json`'s
    /// `front_end`): half a degree a car drawn, held in a shoot, less 360
    /// once past 360.
    #[test]
    fn the_front_end_turns_half_a_degree_a_car() {
        let mut spin = FrontEndSpin::default();
        assert_eq!(spin.units(), 0);
        spin.car_drawn(false);
        assert_eq!((spin.degrees, spin.units()), (0.5, 91));
        spin.car_drawn(true);
        assert_eq!(spin.units(), 91);
        assert_eq!(spin.after_car(false).units(), 182);
        let at = |degrees: f32| FrontEndSpin { degrees };
        assert_eq!(at(180.0).units(), 32768);
        assert_eq!(at(359.5).units(), 65444);
        // 360 itself stays; the next half degree wraps.
        let mut spin = at(359.5);
        spin.car_drawn(false);
        assert_eq!(spin.degrees, 360.0);
        spin.car_drawn(false);
        assert_eq!(spin.degrees, 0.5);
        assert!((at(180.0).turn() - std::f32::consts::PI).abs() < 1e-6);
    }

    /// The front wheels' camber (`0x6270A2..0x627102`, the vectors'
    /// `camber`): 637 units with the camber kit or the coil-overs, 1274 with
    /// both, none at the far levels or at the rear, and the tops leaning in.
    #[test]
    fn the_suspension_parts_tilt_the_front_wheels_in() {
        let mut parts = [false; 68];
        assert_eq!(front_camber_units(&parts, 0), 0);
        parts[CAMBER_KIT_PART] = true;
        assert_eq!(front_camber_units(&parts, 0), 637);
        assert_eq!(front_camber_units(&parts, 1), 637);
        assert_eq!(front_camber_units(&parts, 2), 0);
        parts[COIL_OVER_PART] = true;
        assert_eq!(front_camber_units(&parts, 0), 1274);
        assert_eq!(front_camber_units(&[], 0), 0);
        assert_eq!(wheel_camber(1274, 0), 1274);
        assert_eq!(wheel_camber(1274, 1) & 0xFFFF, 64262);
        assert_eq!((wheel_camber(1274, 2), wheel_camber(1274, 3)), (0, 0));
        // Wheel 0 on +y, wheel 1 on -y: each top moves toward y = 0, by
        // 6.998 degrees, and the pivot stays.
        let radius = 0.314;
        for (wheel, y) in [(0usize, 0.73f32), (1, -0.73)] {
            let pivot = [1.39, y, 0.1];
            let top = cambered([1.39, y, 0.1 + radius], pivot, wheel_camber(1274, wheel));
            assert!(top[1].abs() < y.abs(), "wheel {wheel}: {top:?}");
            let lean = ((y - top[1]).abs() / radius).asin().to_degrees();
            assert!((lean - 6.9983).abs() < 1e-3, "{lean}");
            assert_eq!(cambered(pivot, pivot, wheel_camber(1274, wheel)), pivot);
        }
        assert_eq!(cambered([1.0, 2.0, 3.0], [0.0; 3], 0), [1.0, 2.0, 3.0]);
    }
}
