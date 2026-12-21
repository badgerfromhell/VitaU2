//! What a car's surfaces are made of, out of the game's own material table.
//!
//! The 240SX's geometry references 26 texture hashes and **three** of them
//! resolve. A byte search across all 1,574 files in the install puts 23 of
//! them nowhere but the geometry that names them, and the car's own pack is
//! called `Global\Pipeline\CarTemplateTextures_240SX.tpk` and holds 70
//! textures the geometry never asks for.
//!
//! That is not a lookup failure. Paint, glass, chrome and the light lenses
//! are not textured in Underground 2, they are shaded, and the value the
//! runtime had been treating as an unresolvable texture hash is a **material
//! name hash**. `GLOBALB.BUN` carries the table: 186 records of 160 bytes
//! under chunk `0x00135200`, each holding the hash, an ASCII name and 28
//! floats of shader parameters.
//!
//! So `A6348EE3` is not a missing texture, it is `HEADLIGHTGLASS`. `471A1DCA`
//! is `WINDSHIELD`. `54949AFD` is `CHROME`, `78743CA1` is `RUBBER`, and
//! `93C0EAF6` is `METPAINTSILVER`, which is what the 240SX is painted.
//!
//! The stock paint per car is its own table, chunk `0x00034601`, indexed by
//! the same car index as `CarTypeInfo`: record 3 is the 240SX and it reads
//! "Silver".

/// The material table: name, hash and shader parameters, 186 records.
const CHUNK_MATERIALS: u32 = 0x0013_5200;
/// The per-car stock paint table, 107 records of `0x40`.
const CHUNK_STOCK_PAINT: u32 = 0x0003_4601;
/// Bytes per stock-paint record.
const STOCK_PAINT_STRIDE: usize = 0x40;
/// Every material record is this size, on all 186.
const MATERIAL_SIZE: usize = 0xA0;
/// Where the name starts inside a material record.
const MATERIAL_NAME_AT: usize = 0x14;
/// And where the float block does.
const MATERIAL_PARAMS_AT: usize = 0x30;
/// How many floats follow. `(0xA0 - 0x30) / 4`.
pub const MATERIAL_PARAMS: usize = 28;
/// Guards a corrupt table from consuming the heap.
const MAX_MATERIALS: usize = 4096;

/// The environment maps, which are what make paint read as paint. Ordinary
/// TPKs under a `0xB3300000` container, six textures each, which are the six
/// faces of a 256x256 RGBA8 cube with a full mip chain: `6 * 256 * 256 * 4 *
/// 4/3` is 2,097,152 and the files are that plus a 1,024-byte header.
pub const ENVMAP_PATHS: [&str; 2] = [
    "ux0:data/nfsu2/FRONTEND/ENVMAPS/Showroom.bin",
    "ux0:data/nfsu2/FRONTEND/ENVMAPS/ElaborareGT.bin",
];
/// Faces in an environment map.
pub const ENVMAP_FACES: usize = 6;

/// How a surface should be drawn, from what the game calls it.
///
/// Derived from the material's own name rather than from the part name, which
/// is what `gizmo_nfs::group_of` uses and which gets glass wrong: the
/// windscreen is a material run inside a body part, and the only parts the
/// 240SX calls "Glass" are `DECAL_FRONT_WINDOW` and `DECAL_REAR_WINDOW`, the
/// banner stickers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SurfaceClass {
    /// Body paint. Takes the car's colour and the environment map.
    Paint,
    /// Glass. Transparent, takes the environment map, and the tint variants
    /// are a customisation rather than a property of the car.
    Glass,
    /// A light lens, which is emissive when its lamp is on.
    Lamp,
    /// A lamp's reflector, emissive with its lamp but not coloured by it.
    LampReflector,
    /// Polished metal: chrome, mirrors, the chrome wheel finishes.
    Chrome,
    /// Tyre rubber.
    Tyre,
    /// Anything ordinary: plastics, trim, the interior, the underbody.
    #[default]
    Plain,
}

/// One row of the material table.
#[derive(Clone, Debug, PartialEq)]
pub struct CarMaterial {
    pub hash: u32,
    pub name: String,
    /// The twenty-eight shader parameters. Lane 0 is a scalar and lanes 1..3
    /// an RGB triple, then the pattern repeats: `CHROME` reads 0,0,0,0 in
    /// both and `BRAKES` reads 1.0, 0.3, 0.3, 0.3. What the shader does with
    /// them is not decoded, so they are carried rather than interpreted.
    pub params: [f32; MATERIAL_PARAMS],
}

impl CarMaterial {
    /// What this material is, from its name.
    pub fn class(&self) -> SurfaceClass {
        classify(&self.name)
    }
}

/// Materials the geometry uses that `GLOBALB.BUN`'s table does not name.
///
/// Seven of the 37 material hashes a stock car actually binds are missing from
/// chunk `0x00135200`. The largest of them, `0xD6D6080A`, is the body paint on
/// 34 cars and 84,774 triangles, and it occurs **ten times in
/// `SPEED2.EXE` and not at all in `GLOBALB.BUN`**, so it is built into the
/// executable rather than shipped in the table.
///
/// The census is decisive about what each one is. Over all 57 car folders,
/// with the stock part selection, against `gizmo_nfs::group_of`'s part groups
/// and the share of runs whose texture resolved:
///
/// | hash | cars | triangles | dominant group | textured |
/// |---|---:|---:|---|---:|
/// | `D6D6080A` | 34 | 84,774 | Paint 76,585 | 0% |
/// | `B57AEF2E` | 5 | 32,328 | Paint, only Paint | 0% |
/// | `A7366AE6` | 28 | 4,503 | Paint, only Paint | 0% |
/// | `721AFF7C` | 5 | 8,578 | Chrome 8,132 | 0% |
/// | `D6640DFF` | 29 | 2,516 | Trim, only Trim | 94% |
/// | `F7FC7674` | 16 | 1,744 | Headlight 1,202, Brakelight 542 | 0% |
/// | `9C645529` | 23 | 1,034 | Headlight, only Headlight | 0% |
///
/// A hash that appears on 34 cars against one part group is that group's
/// material, so these are classified from the census. They carry no name and
/// no parameters, which is the difference between this and the table.
const UNTABLED: [(u32, SurfaceClass); 7] = [
    (0xD6D6_080A, SurfaceClass::Paint),
    (0xB57A_EF2E, SurfaceClass::Paint),
    (0xA736_6AE6, SurfaceClass::Paint),
    (0x721A_FF7C, SurfaceClass::Chrome),
    (0xD664_0DFF, SurfaceClass::Plain),
    // Housings, not lenses. The census only said "Headlight", and both were
    // called `Lamp` on that, which sent them to `..._GLASS_OFF`. The two
    // textures settle it: `240SX_KIT00_HEADLIGHT_GLASS_OFF` is a 64x64 fluted
    // lens at a uniform alpha 221, and `240SX_KIT00_HEADLIGHT_OFF` is a
    // 128x128 opaque black shell with a grey swatch in one corner. These two
    // runs are the big surface that *encloses* the `HEADLIGHTGLASS` run
    // (y 0.366..0.650 against 0.406..0.594), so they are the shell.
    (0xF7FC_7674, SurfaceClass::LampReflector),
    (0x9C64_5529, SurfaceClass::LampReflector),
];

/// The class of a material the table does not name, from the census.
pub fn untabled_class(hash: u32) -> Option<SurfaceClass> {
    UNTABLED
        .iter()
        .find(|(known, _)| *known == hash)
        .map(|(_, class)| *class)
}

/// The class a material name belongs to.
///
/// The names are the game's own and the test below walks every one of the 186
/// to check nothing lands somewhere absurd.
pub fn classify(name: &str) -> SurfaceClass {
    let name = name.to_ascii_uppercase();
    // Order matters. `HEADLIGHTGLASS` has to be a lamp before it is glass,
    // and `MAGCHROME` chrome before `MAG*` is anything else.
    if name.contains("REFLECTOR") {
        return SurfaceClass::LampReflector;
    }
    if name.contains("HEADLIGHT") || name.contains("BRAKELIGHT") || name.contains("TAILLIGHT") {
        return SurfaceClass::Lamp;
    }
    if name.contains("WINDSHIELD") || name.contains("WINDOW") {
        return SurfaceClass::Glass;
    }
    if name.contains("PAINT") {
        return SurfaceClass::Paint;
    }
    if name.contains("CHROME") || name == "MIRROR" || name.contains("MAGSILVER") {
        return SurfaceClass::Chrome;
    }
    if name == "RUBBER" {
        return SurfaceClass::Tyre;
    }
    SurfaceClass::Plain
}

impl CarMaterial {
    /// Lanes 1 to 3 as an 8-bit diffuse multiplier.
    ///
    /// For everything that is not body paint these lanes really are a colour:
    /// `CHROME` reads 0, 0, 0, `BRAKES` 0.3, 0.3, 0.3, `DRIVER` 0, 0, 0 and
    /// `METPAINTGRAY` 0.05, 0.05, 0.05. They run past 1.0 on bright materials,
    /// so they are a multiplier rather than a colour, and they are clamped.
    ///
    /// The `METPAINT*` family is the exception and the reason
    /// [`paint_colour`] exists: its lanes all sit near 1.0 because they
    /// modulate a base colour that is not in this table.
    pub fn diffuse(&self) -> [u8; 3] {
        let channel =
            |lane: usize| -> u8 { (self.params[lane].clamp(0.0, 1.0) * 255.0).round() as u8 };
        [channel(1), channel(2), channel(3)]
    }

    /// The shader parameters `0x5BD4A0` builds from this record for
    /// `IDI_CAR_FX`, with the alpha ends `0x5BB5B0` forces. See
    /// [`CarShader`].
    pub fn shader(&self) -> CarShader {
        let mut params = self.params;
        if let Some((min, max)) = forced_alpha(self.hash) {
            params[8] = min;
            params[9] = max;
        }
        CarShader::from_params(&params)
    }
}

/// `0x5BB5B0`: the alpha ends (lanes 8 and 9) it writes over a material's
/// own, by hash, from the pairs at `0x7FF060..0x7FF084`. Canon, and only in
/// `SPEED2.EXE`'s `.data`.
pub fn forced_alpha(hash: u32) -> Option<(f32, f32)> {
    Some(match hash {
        // WINDOWMASK, MOLDINGS, WINDSHIELD: 0x7FF060, 0x7FF070.
        0x3ED7_0C43 | 0x12C9_453C | 0x471A_1DCA => (GLASS_ALPHA_MIN, GLASS_ALPHA_MAX),
        // 0x7FF064, 0x7FF074.
        0x89F2_3A14 | 0x8994_6400 => (0.3, 1.0),
        // 0x7FF068, 0x7FF078.
        0x8050_CA3F | 0x8A61_6C4C | 0xD68E_A0C1 | 0xD6EC_76D5 => (0.4, 1.0),
        // 0x7FF06C, 0x7FF07C.
        0x2388_DD82 | 0x23E6_A3F4 | 0x23E6_B396 | 0x6CF4_1096 | 0x8062_E2C0 | 0x8CBE_3497
        | 0x8CB6_94ED | 0x8CB6_1DCD | 0x8CB9_5E6B | 0x8CBC_02EC | 0xC9D2_B801 | 0xB364_5F81 => {
            (0.5, 1.0)
        }
        // CLEARPLASTIC, HEADLIGHTGLASS: 0x7FF080, 0x7FF084.
        0x33A2_6CB6 | 0xA634_8EE3 => (0.4, 0.8),
        _ => return None,
    })
}

/// `bStringHash("CARSKIN")`: the body paint's material hash, which the car
/// renderer `0x6162E0` points at the car's paint material (`0x48D860`).
pub const CARSKIN: u32 = 0xD6D6_080A;
/// Redirected to the paint as well, the same three calls later.
pub const CARSKIN_ALSO: u32 = 0xA736_6AE6;
/// The trunk audio's paint key (TRUNK_AUDIO.md, N22): the CUSTOM layouts'
/// `<CAR>_KIT03_TRUNK_AUDIO_A` alone carry it, pointed at the audio paint's
/// material (`+0x39C`), which is the base paint's: no screen fits slot 72
/// (`0x53BD50` has no row for it), so `0x61D790` falls back to the base.
pub const AUDIO_PAINT_KEY: u32 = 0x5BE7_2F1C;

/// `bStringHash("DEFAULT")`: the material a run whose hash the table does
/// not hold draws with. `GLOBALB.BUN`'s chunk loader `0x48E070` makes it
/// the fallback as the table loads (`0x48E0D5`: `cmp [esi+0xC],
/// 0x2C420D64`, `mov [0x7F399C], esi`), which the solid loader `0x493BB0`
/// (`0x493D77`), `0x48F6A0` and `0x48AC50` answer with: full white
/// diffuse, full specular, a little environment (record payload `0x1AF0`).
/// The styled lamps' housings (`HEADLIGHT`, `F7FC7674`) and `CARBONFIBRE`
/// are such runs (`tools/research-lamps`).
pub const DEFAULT_MATERIAL: u32 = 0x2C42_0D64;

/// The fallback before `GLOBALB.BUN`'s table loads (`0x830BD8`, which
/// `0x48CD60` zeroes and the unloader `0x48E293` puts back): black, with no
/// specular and no reflection. The port uses it only with no table.
pub const MISSING_SHADER: CarShader = CarShader {
    diffuse_min: [0.0; 4],
    diffuse_range: [0.0; 4],
    specular_min: [0.0; 3],
    specular_range: [0.0; 3],
    specular_power: 0.0,
    envmap_power: 0.0,
    envmap_min: [0.0; 3],
    envmap_range: [0.0; 3],
};

/// One material's parameters for the car shader, `IDI_CAR_FX`, as `0x5BD4A0`
/// builds them from the record's 28 floats (lane `n` is record `+0x30 + 4n`).
///
/// Each group is a scalar and an RGB it scales: diffuse at its minimum
/// (lanes 0 to 3) and its maximum (4 to 7), the alpha's ends (8, 9), the
/// specular power (10), specular at its minimum (11 to 14) and maximum (15 to
/// 18), the environment map's power (19), and the environment at its minimum
/// (20 to 23) and maximum (24 to 27). A range is the maximum less the
/// minimum; the shader takes `min + range * t` with `t` the facing term.
/// `0x7FF060` forces the glass's alpha lanes over this, see
/// [`GLASS_ALPHA_MIN`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CarShader {
    /// RGB and alpha.
    pub diffuse_min: [f32; 4],
    pub diffuse_range: [f32; 4],
    pub specular_min: [f32; 3],
    pub specular_range: [f32; 3],
    /// Lane 10 times `0x800B94`, 1.1.
    pub specular_power: f32,
    pub envmap_power: f32,
    /// Both halved (`0x784260`), which the pixel shader's doubling undoes.
    pub envmap_min: [f32; 3],
    pub envmap_range: [f32; 3],
}

/// `0x800B94`: the specular power's scale.
const SPECULAR_POWER_SCALE: f32 = 1.1;

impl CarShader {
    pub fn from_params(params: &[f32; MATERIAL_PARAMS]) -> Self {
        let scaled = |scalar: usize, factor: f32| {
            [
                params[scalar + 1] * params[scalar] * factor,
                params[scalar + 2] * params[scalar] * factor,
                params[scalar + 3] * params[scalar] * factor,
            ]
        };
        let less = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
        let diffuse_min = scaled(0, 1.0);
        let diffuse_max = scaled(4, 1.0);
        let specular_min = scaled(11, 1.0);
        let specular_max = scaled(15, 1.0);
        let envmap_min = scaled(20, 0.5);
        let envmap_max = scaled(24, 0.5);
        let diffuse_range = less(diffuse_max, diffuse_min);
        CarShader {
            diffuse_min: [diffuse_min[0], diffuse_min[1], diffuse_min[2], params[8]],
            diffuse_range: [
                diffuse_range[0],
                diffuse_range[1],
                diffuse_range[2],
                params[9] - params[8],
            ],
            specular_min,
            specular_range: less(specular_max, specular_min),
            specular_power: params[10] * SPECULAR_POWER_SCALE,
            envmap_power: params[19],
            envmap_min,
            envmap_range: less(envmap_max, envmap_min),
        }
    }
}

/// The colour a named paint actually is.
///
/// **This part is authored, and it is the only authored thing in this module.**
/// The material *name* is the game's own - the 240SX's stock paint really is
/// `METPAINTSILVER` - but no lane of the 28-float block is an RGB. Checked
/// across `METPAINTSILVER`, `RED`, `BLUE`, `YELLOW`, `GREEN`, `BLACK` and
/// `GOLD`: every lane sits near 1.0 on all seven, so they are gloss, fresnel
/// and environment coefficients applied over a base colour that lives
/// somewhere this has not found. `METPAINTBLUE`'s lanes 1 to 3 are
/// 0.946, 0.792, 0.928, which is not blue by any reading.
///
/// So the name is decoded and the swatch behind it is not. Rather than paint
/// the car an invented blue as the old `shader_color` did, this reads the
/// colour word out of the canon name and gives it a plausible swatch. Wrong
/// in the exact shade, right in the hue, and honest about which is which.
pub fn paint_colour(material_name: &str) -> Option<[u8; 3]> {
    let name = material_name.to_ascii_uppercase();
    let rest = name.strip_prefix("METPAINT")?;
    Some(match rest {
        "SILVER" => [188, 192, 198],
        "GRAY" | "GREY" => [92, 95, 100],
        "BLACK" => [28, 29, 33],
        "RED" => [166, 28, 30],
        "BLUE" => [34, 72, 158],
        "GREEN" => [34, 122, 62],
        "YELLOW" => [222, 190, 40],
        "GOLD" => [186, 150, 62],
        // METPAINT_1 through _30 are numbered slots with no colour word, and
        // every one of them carries METPAINTSILVER's exact parameters.
        _ => return None,
    })
}

fn le_u32(bytes: &[u8], at: usize) -> Option<u32> {
    bytes
        .get(at..at + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn le_f32(bytes: &[u8], at: usize) -> Option<f32> {
    le_u32(bytes, at).map(f32::from_bits)
}

/// Walks the chunk tree, calling `visit` with the payload of every chunk
/// whose id is `wanted`.
fn for_each_chunk(bytes: &[u8], wanted: u32, visit: &mut impl FnMut(usize, usize)) {
    fn walk(
        bytes: &[u8],
        start: usize,
        end: usize,
        depth: u32,
        wanted: u32,
        visit: &mut impl FnMut(usize, usize),
    ) {
        if depth > 8 {
            return;
        }
        let mut at = start;
        while at + 8 <= end {
            let (Some(id), Some(size)) = (le_u32(bytes, at), le_u32(bytes, at + 4)) else {
                return;
            };
            let size = size as usize;
            let payload = at + 8;
            if payload + size > end {
                return;
            }
            if id == wanted {
                visit(payload, size);
            }
            if id & 0x8000_0000 != 0 && size != 0 {
                walk(bytes, payload, payload + size, depth + 1, wanted, visit);
            }
            at = payload + size;
        }
    }
    walk(bytes, 0, bytes.len(), 0, wanted, visit);
}

/// Every material the bundle names.
pub fn parse_material_table(globalb: &[u8]) -> Vec<CarMaterial> {
    let mut out = Vec::new();
    for_each_chunk(globalb, CHUNK_MATERIALS, &mut |payload, size| {
        if out.len() >= MAX_MATERIALS || size < MATERIAL_SIZE {
            return;
        }
        let Some(hash) = le_u32(globalb, payload + 0x0C) else {
            return;
        };
        let name_end = payload + MATERIAL_PARAMS_AT;
        let raw = &globalb[payload + MATERIAL_NAME_AT..name_end.min(globalb.len())];
        let end = raw.iter().position(|byte| *byte == 0).unwrap_or(raw.len());
        let Ok(name) = std::str::from_utf8(&raw[..end]) else {
            return;
        };
        if name.is_empty() || !name.bytes().all(|b| b.is_ascii_graphic() || b == b' ') {
            return;
        }
        let mut params = [0.0f32; MATERIAL_PARAMS];
        for (lane, slot) in params.iter_mut().enumerate() {
            match le_f32(globalb, payload + MATERIAL_PARAMS_AT + lane * 4) {
                Some(value) if value.is_finite() => *slot = value,
                _ => return,
            }
        }
        out.push(CarMaterial {
            hash,
            name: name.to_string(),
            params,
        });
    });
    out
}

/// The paint a car leaves the showroom in.
#[derive(Clone, Debug, PartialEq)]
pub struct StockPaint {
    /// The car index, the same index `CarTypeInfo` uses.
    pub car: u32,
    /// Human-readable, straight out of the record: "Silver", "Metal",
    /// "Graphite Black w/ Silver Stripe".
    pub name: String,
    /// The material hash, which resolves in [`parse_material_table`].
    pub material: u32,
}

/// Every stock paint entry, in table order.
///
/// Cars 0 to 30 have one entry each and the traffic vehicles above that have
/// up to eight colour variants, which is why this returns the whole table
/// rather than one row per car.
pub fn parse_stock_paints(globalb: &[u8]) -> Vec<StockPaint> {
    let mut out = Vec::new();
    for_each_chunk(globalb, CHUNK_STOCK_PAINT, &mut |payload, size| {
        for index in 0..size / STOCK_PAINT_STRIDE {
            let at = payload + index * STOCK_PAINT_STRIDE;
            let (Some(car), Some(material)) = (le_u32(globalb, at), le_u32(globalb, at + 0x2C))
            else {
                return;
            };
            let raw = &globalb[at + 8..(at + 0x2C).min(globalb.len())];
            let end = raw.iter().position(|byte| *byte == 0).unwrap_or(raw.len());
            let Ok(name) = std::str::from_utf8(&raw[..end]) else {
                continue;
            };
            if name.is_empty() {
                continue;
            }
            out.push(StockPaint {
                car,
                name: name.to_string(),
                material,
            });
        }
    });
    out
}

/// The first stock paint listed for a car index.
pub fn stock_paint_for_car(globalb: &[u8], car: u32) -> Option<StockPaint> {
    parse_stock_paints(globalb)
        .into_iter()
        .find(|paint| paint.car == car)
}

/// EA's `bStringHash`, which is how the car packs key their textures.
///
/// The same function `sky` uses; duplicated rather than depended on so the
/// two modules stay independent, and pinned by the same material-table oracle.
pub fn bstring_hash(name: &str) -> u32 {
    let mut hash: u32 = 0xFFFF_FFFF;
    for byte in name.as_bytes() {
        hash = hash.wrapping_mul(33).wrapping_add(*byte as u32);
    }
    hash
}

/// The texture a lamp run uses, by name.
///
/// The rear lamp cluster looked textureless and it is not. All four of
/// `240SX_KIT00_BRAKELIGHT_A`'s material runs carry full `0..1` UVs, so each
/// is mapped across a whole texture, and the textures are in the car's own
/// pack - they simply are not keyed by anything the geometry hands over.
/// Neither the per-run material hash nor `material_refs` resolves against the
/// pack; both are material identifiers rather than texture references.
///
/// What the pack is keyed by is the **name**, hashed. The names were
/// recovered by hashing candidates against the pack's own keys:
///
/// | hash | name | size |
/// |---|---|---|
/// | `56CE1F7D` | `240SX_KIT00_BRAKELIGHT_OFF` | 128x64 |
/// | `C94CDE16` | `240SX_KIT00_BRAKELIGHT_GLASS_OFF` | 64x32 |
/// | `02D1480A` | `240SX_KIT00_HEADLIGHT_OFF` | 128x128 |
/// | `AAE17C63` | `240SX_KIT00_HEADLIGHT_GLASS_OFF` | 64x64 |
/// | `081CE3B6` | `240SX_CENTRE_BRAKELIGHT_OFF` | 128x64 |
///
/// That scheme plus the `STYLE##` upgrade variants names 71 of the pack's 73
/// textures, which is what makes it the file's convention rather than a lucky
/// guess. There is no `_ON` counterpart to any of them: a lit lamp is the
/// additive pass over the same texture, which is how this runtime already
/// draws it.
///
/// So the red, the amber and the white reversing cutout are painted in
/// `..._GLASS_OFF`, and the panel between them in `..._OFF`. Binding these is
/// what puts them back.
///
/// The name is the part name cut at the lamp word, and nothing after it
/// matters. That is not a simplification, it is what the data says:
/// `lampnamecheck` tries every lamp part in the game against its own car's
/// pack, and **all 3,216 of them, over the 30 player-car folders that
/// parse**, resolve on the cut. Of the 2,004 that name a side, a name that
/// keeps the side resolves for **none**: not one car ships a
/// `..._HEADLIGHT_LEFT_OFF`.
///
/// Cutting rather than stripping suffixes is what makes it work. **Part names
/// are truncated to 27 characters on disk**, so the tail arrives cut
/// anywhere: the census over the shipping geometry finds `_L`, `_LE`,
/// `_LEF`, `_LEFT`, `_LEFT_`, `_LEFT_A`, the same six on the right, a bare
/// `_`, and `_TR`, `_TRUN`, `_TRUNK` for the half of a split tail light that
/// rides on the boot lid. The 240SX's own left headlight is
/// `240SX_KIT00_HEADLIGHT_LEFT_`: v46 stripped no LOD letter, then failed to
/// strip `_LEFT` because of the trailing underscore, and asked the pack for
/// `240SX_KIT00_HEADLIGHT_LEFT_GLASS_OFF`, which does not exist. The right
/// headlight is `240SX_KIT00_HEADLIGHT_RIGHT`, one character shorter, and
/// resolved. That is the whole of "one is different from the other": the
/// left had no texture at all.
/// Distinct RGB triples below which a texture carries no image.
///
/// Not every `_GLASS_OFF` is a lens. Measured over the 240SX's own pack:
///
/// | texture | size | distinct RGB | alpha | what it is |
/// |---|---|---|---|---|
/// | `..._HEADLIGHT_GLASS_OFF` | 64x64 | **264** | 221 | a fluted lens, luminance 0 to 255 |
/// | `..._BRAKELIGHT_GLASS_OFF` | 64x32 | **5** | 119 | 2,048 of 2,052 pixels identical pure black |
/// | `..._STYLE01_HEADLIGHT_GLASS_OFF` | 32x32 | 4 | - | flat |
/// | `..._STYLE04_HEADLIGHT_GLASS_OFF` | 128x64 | 5 | - | flat |
///
/// So the headlight's glass is art and the brake light's is a tint sheet, and
/// eight separates them by a factor of thirty in either direction. The four
/// strays in each flat texture are its own border pixels.
const IMAGE_MIN_DISTINCT_COLOURS: usize = 8;

/// Whether RGBA8 pixels carry an image rather than one flat colour.
///
/// The question this answers is which surface of a lamp should wear which
/// texture. `lamp_texture_name` sends `SurfaceClass::Lamp` to `_GLASS_OFF`
/// because on the headlight that is the lens; on the brake light `_GLASS_OFF`
/// is a uniform 47%-opaque black sheet and the red and amber live in `_OFF`,
/// so the 44 lens triangles drew flat black while the light sat on surfaces
/// the additive pass never reaches.
///
/// Counting colours rather than naming the texture keeps this a property of
/// the data: a car whose brake glass *is* art keeps it.
pub fn carries_an_image(rgba: &[u8]) -> bool {
    let mut seen = [0u32; 8];
    let mut count = 0usize;
    for pixel in rgba.chunks_exact(4) {
        let colour = u32::from(pixel[0]) << 16 | u32::from(pixel[1]) << 8 | u32::from(pixel[2]);
        if seen[..count].contains(&colour) {
            continue;
        }
        if count == seen.len() {
            return true;
        }
        seen[count] = colour;
        count += 1;
    }
    count >= IMAGE_MIN_DISTINCT_COLOURS
}

/// The lamp placeholders a lamp solid's texture slots name, and which of the
/// fitted lamp's textures the original's replacement table puts in each
/// (`0x631E20`, `0x638190`, `0x60C940`; `tools/research-run95/NEON.md` B.3):
/// the plain slots take the lamp part's `_OFF`, the glass slots its
/// `_GLASS_OFF`, the centre slots the car's `<CAR>_CENTRE_BRAKELIGHT_OFF`,
/// whatever the run's material. The same names for a lit lamp: its glow is
/// the material's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LampSlot {
    Off,
    GlassOff,
    Centre,
}

pub const LAMP_PLACEHOLDERS: [(&str, &str, LampSlot); 10] = [
    ("HEADLIGHT_LEFT", "HEADLIGHT", LampSlot::Off),
    ("HEADLIGHT_RIGHT", "HEADLIGHT", LampSlot::Off),
    ("HEADLIGHT_GLASS_LEFT", "HEADLIGHT", LampSlot::GlassOff),
    ("HEADLIGHT_GLASS_RIGHT", "HEADLIGHT", LampSlot::GlassOff),
    ("BRAKELIGHT_LEFT", "BRAKELIGHT", LampSlot::Off),
    ("BRAKELIGHT_RIGHT", "BRAKELIGHT", LampSlot::Off),
    ("BRAKELIGHT_GLASS_LEFT", "BRAKELIGHT", LampSlot::GlassOff),
    ("BRAKELIGHT_GLASS_RIGHT", "BRAKELIGHT", LampSlot::GlassOff),
    ("BRAKELIGHT_CENTRE", "BRAKELIGHT", LampSlot::Centre),
    ("BRAKELIGHT_GLASS_CENTRE", "BRAKELIGHT", LampSlot::Centre),
];

/// `bStringHash` carried on from a name's hash (`0x43DB80`): the hash of
/// the name with `suffix` appended.
pub fn continue_hash(seed: u32, suffix: &str) -> u32 {
    suffix.bytes().fold(seed, |hash, byte| {
        hash.wrapping_mul(33).wrapping_add(u32::from(byte))
    })
}

/// The bases the car's lamp placeholders continue, by hash (`0x4951F0`
/// through `0x61B500`): the fitted head lamp part's `TEXTURE_NAME`
/// (`0x10C98090`, car slot 14) and the fitted brake lamp part's (slot 15),
/// `HEADLIGHT` or `BRAKELIGHT` itself when the part or its attribute is
/// missing. Every placeholder on the car takes its lamp's, whichever solid
/// carries it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LampBases {
    pub head: Option<u32>,
    pub brake: Option<u32>,
    /// Whether each lamp is the car's stock part (level 0), head then
    /// brake: item 15's lens art stays on the stock lamps alone (see
    /// `player_car`'s placeholder binding).
    pub stock: [bool; 2],
}

impl LampBases {
    /// Whether the lamp `lamp` is the stock part.
    pub fn is_stock(&self, lamp: &str) -> bool {
        match lamp {
            "HEADLIGHT" => self.stock[0],
            _ => self.stock[1],
        }
    }

    /// The base of the lamp `lamp`, `HEADLIGHT` or `BRAKELIGHT`.
    pub fn base(&self, lamp: &str) -> u32 {
        match lamp {
            "HEADLIGHT" => self.head,
            _ => self.brake,
        }
        .unwrap_or_else(|| bstring_hash(lamp))
    }
}

/// What a run on a lamp placeholder binds: the texture by hash, which kind
/// of slot it is, and the same lamp's `_OFF` (the lamp art, for a lens whose
/// `_GLASS_OFF` is a flat tint sheet).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LampTexture {
    pub hash: u32,
    pub kind: LampSlot,
    pub off: u32,
    /// Whether its lamp is the car's stock part.
    pub stock: bool,
}

/// The texture the original binds to a run on the lamp placeholder slot
/// `slot_hash` (`0x631E20`, `0x638190`, `0x60C940`): the lamp's base
/// ([`LampBases`]) continued with `_OFF` or `_GLASS_OFF`, or the car's
/// `<CAR>_CENTRE_BRAKELIGHT_OFF`. `None` when the slot is no placeholder.
/// Until 2026-10-03 the base was the solid's name cut at the lamp word,
/// and a solid's name is clipped to 27 characters: the Mustang GT's,
/// Navigator's, Lancer's and Impreza's styled lamps, 60 parts
/// (`lampbaseprobe`), lost the word and drew nothing (run 0103 mark 17).
pub fn lamp_placeholder_hash(slot_hash: u32, bases: &LampBases, car: &str) -> Option<LampTexture> {
    let (_, lamp, kind) = LAMP_PLACEHOLDERS
        .iter()
        .find(|(name, _, _)| bstring_hash(name) == slot_hash)?;
    let base = bases.base(lamp);
    let off = continue_hash(base, "_OFF");
    let hash = match kind {
        LampSlot::Centre => bstring_hash(&format!(
            "{}_CENTRE_BRAKELIGHT_OFF",
            car.to_ascii_uppercase()
        )),
        LampSlot::GlassOff => continue_hash(base, "_GLASS_OFF"),
        LampSlot::Off => off,
    };
    Some(LampTexture {
        hash,
        kind: *kind,
        off,
        stock: bases.is_stock(lamp),
    })
}

pub fn lamp_texture_name(part_name: &str, surface: SurfaceClass) -> Option<String> {
    let upper = part_name.to_ascii_uppercase();
    let token = ["HEADLIGHT", "BRAKELIGHT"]
        .into_iter()
        .find(|token| upper.contains(token))?;
    let base = &upper[..upper.rfind(token)? + token.len()];
    Some(match surface {
        // The lens, and only the lens. Handing `_GLASS_OFF` to every surface
        // classed `Lamp` put the fluted, alpha-221 lens over the whole
        // headlight shell, and made the two sides differ, because the left
        // carries one material run the right does not.
        SurfaceClass::Lamp | SurfaceClass::Glass => format!("{base}_GLASS_OFF"),
        // The shell, its mouldings, and the chrome ring, which point-samples
        // the grey swatch in the shell texture's corner rather than carrying
        // a mapping of its own: its whole run is one UV, (0.061, 0.062).
        SurfaceClass::LampReflector | SurfaceClass::Plain | SurfaceClass::Chrome => {
            format!("{base}_OFF")
        }
        // Body paint reaches into a lamp part - the painted lip around the
        // 240SX's headlight is a `0xD6D6080A` run inside `HEADLIGHT_LEFT_A` -
        // and it is never textured on any of the 34 cars that carry it. Its
        // UV is a degenerate speck, and on this car that speck lands on pure
        // black, so binding it painted the lip black instead of silver.
        SurfaceClass::Paint | SurfaceClass::Tyre => return None,
    })
}

/// How much of its own colour a surface keeps with no light on it, and how
/// much a fully lit face adds on top.
///
/// Underground 2 is a night game. The world carries its night baked into the
/// vertex colours and the range is enormous: road under a lamp post reads
/// `203 168 117` and the same road thirty metres away reads `7 8 11`. The car
/// has no baked lighting at all, because it moves, so whatever it gets has to
/// be computed - and until now it got almost nothing.
///
/// The shared `shade` in `main.rs` takes `abs()` of the diffuse term, so a
/// face pointing away from the key is lit exactly as brightly as one pointing
/// into it, and floors the result at `0.32`. On `METPAINTSILVER`'s
/// `188 192 198` that is a car between 60 and 198 in every channel with no
/// dark side anywhere, which is the washed-out silver reported from run 0029.
/// It is also why the badging vanished: `240SX_BADGING` does decode and does
/// bind to the trunk, but chrome lettering on a flat-lit bright silver panel
/// has nothing to read against.
///
/// These are authored, and are the honest kind of authored: they are a
/// lighting model, not game data. Nothing in `GLOBALB.BUN` or `SPEED2.EXE`
/// found so far says how a car is lit; the 28 floats beside each material
/// name are gloss and environment coefficients whose units are unknown. When
/// those are decoded this table should go.
#[derive(Clone, Copy, Debug)]
pub struct SurfaceResponse {
    /// Kept with no light on the face at all.
    pub ambient: f32,
    /// Added by a face turned fully into the key light.
    pub diffuse: f32,
}

impl SurfaceClass {
    pub fn response(self) -> SurfaceResponse {
        let (ambient, diffuse) = match self {
            // Bodywork: enough ambient to stay legible at night, and most of
            // its brightness from the key, so panels turning away from it go
            // dark and the car reads as a shape.
            SurfaceClass::Paint => (0.20, 0.62),
            // A mirror is dark except where it catches something, which at
            // night is a narrow, bright band.
            SurfaceClass::Chrome => (0.12, 0.95),
            // Glass is nearly black at night with a sheen on it.
            SurfaceClass::Glass => (0.10, 0.45),
            // Rubber is the darkest thing on a car and stays dark.
            SurfaceClass::Tyre => (0.08, 0.22),
            // A lens reads bright whether or not the lamp behind it is on;
            // the additive lamp pass adds the lit part on top of this.
            SurfaceClass::Lamp | SurfaceClass::LampReflector => (0.45, 0.55),
            SurfaceClass::Plain => (0.16, 0.50),
        };
        SurfaceResponse { ambient, diffuse }
    }
}

/// How opaque an untextured car surface is drawn.
///
/// Every value here is 255 except glass, and glass is **authored**, which in
/// this project needs saying out loud.
///
/// Car glass is not textured in Underground 2 - it is shaded, and the 240SX's
/// pack holds no `WINDOW` or `GLASS` texture at all - so it takes the
/// untextured path in `region_cook`, which wrote `rgba8(lit, 255)`. It is
/// classified `Glass` correctly and routed to `WorldAlphaMode::Blend`
/// correctly, and then full alpha made the blend a no-op. That is the whole of
/// why the windows have been solid since the car was first drawn.
///
/// The number cannot be read out of the data. The material table carries 28
/// floats per material and `WINDSHIELD`'s are undecoded gloss and environment
/// coefficients; nothing in them has been shown to be an opacity. So this is
/// ours, and 160 of 255 is the reasoning rather than a measurement: the
/// environment maps are decoded but not yet composited (item 14), so a window
/// that is too clear shows an unlit interior and reads as a hole in the car
/// rather than as glass. Two thirds opaque keeps the glazing reading as a
/// surface while letting the pillars and the seats through. Expect to move it
/// once item 14 puts a reflection on top.
pub fn surface_alpha(surface: SurfaceClass) -> u8 {
    match surface {
        SurfaceClass::Glass => GLASS_ALPHA,
        _ => 255,
    }
}

/// See [`surface_alpha`]. Named so a run log or a probe can quote it.
///
/// Only the alpha the car is cooked with now: the runtime rewrites the glass
/// every frame with [`glass_alpha`], the original's.
pub const GLASS_ALPHA: u8 = 160;

/// `IDI_CAR_FX`'s window alpha ends, `MinA` and `MaxA`, which `0x5BB5B0`
/// forces over the material table's lanes 8 and 9 from `.data` at
/// `0x7FF060` and `0x7FF070`. They exist only in `SPEED2.EXE`, and the
/// executable was ruled canon on 2026-09-24.
pub const GLASS_ALPHA_MIN: f32 = 0.3;
pub const GLASS_ALPHA_MAX: f32 = 1.0;
/// The global `WINDOW` texture's alpha in `GLOBALB.BUN`, which the shader
/// multiplies in: 253 of 255.
pub const WINDOW_TEXTURE_ALPHA: f32 = 253.0 / 255.0;
/// That texture's name. Its colour, a dark grey of 44 (`carlightprobe`), is
/// what the glass is drawn in: see `car_light`.
pub const WINDOW_TEXTURE: &str = "WINDOW";

/// The paint skin's alpha, which the car shader multiplies the specular by
/// (`texA`): the base paint part's `GLOSS`, 128 on all 390 paint parts in
/// the parts database. The skin is built at runtime from `DUMMY_SKIN<n>`
/// (`CARS/TEXTURES.BIN`), `0x611F10` filling every texel with the paint
/// part's RGB and A = GLOSS (`tools/research-run41-42/REPORT.md` 3.2). This
/// runtime has no skin, so the paint used 1.0 and shone twice as hard: the
/// "car too bright" of runs 0041 and 0042.
pub const PAINT_GLOSS: f32 = 128.0 / 255.0;

/// The hash of the car's own skin texture, `<CAR>_SKIN1`, which its body
/// panels bind and no pack ships (item 52).
pub fn skin_texture_hash(car_name: &str) -> u32 {
    bstring_hash(&format!("{car_name}_SKIN1"))
}

/// The body's main paint, an immediate with no name (`0x638190`): the runs
/// drawn with the `CARSKIN` shader, 56,579 of the 240SX's faces.
pub const SKIN_MAIN: u32 = 0x3C84_D757;

/// What a car texture's alpha stands for, which decides how its faces are
/// drawn. The original sets each texture's pass from its info record's
/// `+0x55` (alpha test) and `+0x56` (blend) bytes (`0x5BCC30`); over the 30
/// player cars' packs and the wheels' (`cartexalpha --census`, 2026-09-28)
/// every texture with a texel under 255 is alpha-tested (144), blended over
/// (183) or added (668), except three of the Celica's headlamp sheets, and
/// the skin: `DUMMY_SKIN<n>` is blend 0, and the alpha composed into it is a
/// gloss mask (VINYLS.md 3.7). So the texels say which it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextureAlpha {
    /// Every texel whole: nothing shows through.
    #[default]
    Whole,
    /// Alpha as coverage: the faces show what is behind where it is low, so
    /// a pass that redraws their triangles whole (the light pass, the
    /// specular) must leave them out.
    Coverage,
    /// Alpha as the specular's mask, `texA`: the composed skin, drawn with
    /// blending off. Drawn blended, a vinyl's gloss of 100 left the body 61%
    /// see-through (run 0057, mark 8).
    Gloss,
    /// Drawn over what is behind at its alpha, writing no depth: the pack's
    /// blend byte 1, 3 or 4 (`0x5BCC30`).
    Over,
    /// Added to what is behind at its alpha (SRCALPHA/ONE), writing no
    /// depth: the pack's blend byte 2 (`0x5BCC30`), 712 of the player cars'
    /// textures, every styled lamp's glass sheet among them. Drawn as
    /// coverage with blending off (research note N48), LUNAR's black sheet hid
    /// the Miata's headlamps and STREETRAY's grey one its tail lamps (run
    /// 0269's screenshots): added, the black adds nothing and the art shows.
    Added,
}

/// Which [`TextureAlpha`] a car texture's RGBA is: the skin's by its hash,
/// otherwise by whether any texel's alpha is under 255.
pub fn texture_alpha(hash: u32, rgba: &[u8]) -> TextureAlpha {
    texture_alpha_in_pack(hash, rgba, None)
}

/// [`texture_alpha`] with the texture's pack blend byte (`+0x56`), when its
/// pack was read: 2 is [`TextureAlpha::Added`] and 1, 3 or 4
/// [`TextureAlpha::Over`], whatever the texels; 0 leaves it to them, the
/// alpha test's coverage (the tyres', `+0x55` 1) or whole.
pub fn texture_alpha_in_pack(hash: u32, rgba: &[u8], blend: Option<u8>) -> TextureAlpha {
    if hash == SKIN_MAIN {
        return TextureAlpha::Gloss;
    }
    match blend {
        Some(2) => TextureAlpha::Added,
        Some(1 | 3 | 4) => TextureAlpha::Over,
        _ if rgba.chunks_exact(4).any(|texel| texel[3] < 255) => TextureAlpha::Coverage,
        _ => TextureAlpha::Whole,
    }
}

/// Whether faces of this texture draw after the car's opaque faces, in its
/// cutout pass: coverage, and what the pack blends over or adds.
pub fn drawn_after_opaque(alpha: TextureAlpha) -> bool {
    matches!(
        alpha,
        TextureAlpha::Coverage | TextureAlpha::Over | TextureAlpha::Added
    )
}

/// The six names the car's render table puts the skin in place of
/// (`tools/research-vinyls/VINYLS.md` 4.1): `<CAR>_SKIN1`, the main paint
/// `0x3C84D757`, `0xA7366AE6` (the skirts and sills), `GLOBAL_SKIN1` (the
/// shared mirrors, exhausts, brakes and audio, onto their swatches),
/// `SPOILER_SKIN` and `ROOF_SKIN`.
pub fn skin_hashes(car_name: &str) -> [u32; 6] {
    [
        skin_texture_hash(car_name),
        SKIN_MAIN,
        0xA736_6AE6,
        0xDDA1_1455,
        0x5C6A_5E31,
        0x9F8A_1249,
    ]
}

/// The car glass's opacity, 0 to 1, for a window whose normal meets the view
/// at `facing` (`N.V`, 1 face-on, 0 edge-on): `texA * (MinA + (MaxA - MinA)
/// * max(N.V, 0.01))` (item 14). About 253 of 255 face-on and 78 edge-on,
/// near-opaque dark glass that turns see-through at a glancing angle.
pub fn glass_alpha(facing: f32) -> f32 {
    WINDOW_TEXTURE_ALPHA
        * (GLASS_ALPHA_MIN + (GLASS_ALPHA_MAX - GLASS_ALPHA_MIN) * facing.clamp(0.01, 1.0))
}

/// The key light the car is shaded against, in the car's own model space,
/// where x is forward, y is lateral and z is up.
///
/// Dominantly vertical on purpose. The car's retained geometry is built once
/// in model space and its vertex colours are baked, so any light with a large
/// horizontal component would be welded to the car and swing around with it
/// as it steered. A street at night is lit from above, so a key that is
/// mostly `+z` is both the right answer and very nearly invariant to heading:
/// the car can turn without its shading turning with it.
const CAR_KEY_LIGHT: [f32; 3] = [0.18, 0.0, 0.983];

/// The lit colour of one car face.
///
/// A real `max(0, n . l)`, not `abs()`: a face turned away from the key gets
/// the surface's ambient and nothing else.
pub fn shade_car(points: [[f32; 3]; 3], base: [u8; 3], surface: SurfaceClass) -> [u8; 3] {
    let ab = [
        points[1][0] - points[0][0],
        points[1][1] - points[0][1],
        points[1][2] - points[0][2],
    ];
    let ac = [
        points[2][0] - points[0][0],
        points[2][1] - points[0][1],
        points[2][2] - points[0][2],
    ];
    let normal = [
        ab[1] * ac[2] - ab[2] * ac[1],
        ab[2] * ac[0] - ab[0] * ac[2],
        ab[0] * ac[1] - ab[1] * ac[0],
    ];
    let length = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();

    let response = surface.response();
    let facing = if length > 1e-5 {
        // Winding on car parts is not reliable enough to tell an outward face
        // from an inward one, and this runtime never enables backface culling,
        // so a signed dot would black out half of every panel at random. The
        // magnitude is the usable quantity; what matters is that a face
        // *edge-on* to the key is dark, which it now is.
        ((normal[0] * CAR_KEY_LIGHT[0]
            + normal[1] * CAR_KEY_LIGHT[1]
            + normal[2] * CAR_KEY_LIGHT[2])
            / length)
            .abs()
            .clamp(0.0, 1.0)
    } else {
        0.0
    };

    let level = response.ambient + response.diffuse * facing;
    [
        (base[0] as f32 * level).clamp(0.0, 255.0) as u8,
        (base[1] as f32 * level).clamp(0.0, 255.0) as u8,
        (base[2] as f32 * level).clamp(0.0, 255.0) as u8,
    ]
}

#[cfg(test)]
mod lamp_texture_tests {
    use super::*;

    /// The five names this was recovered from, and the hashes the 240SX's own
    /// pack keys them by. If the hash or the name scheme drifts, the lamp goes
    /// back to being an untextured blank.
    #[test]
    fn the_recovered_names_hash_to_the_packs_own_keys() {
        for (name, hash) in [
            ("240SX_KIT00_BRAKELIGHT_OFF", 0x56CE_1F7Du32),
            ("240SX_KIT00_BRAKELIGHT_GLASS_OFF", 0xC94C_DE16),
            ("240SX_KIT00_HEADLIGHT_OFF", 0x02D1_480A),
            ("240SX_KIT00_HEADLIGHT_GLASS_OFF", 0xAAE1_7C63),
            ("240SX_CENTRE_BRAKELIGHT_OFF", 0x081C_E3B6),
            // And two short names that are stored untruncated, as a control
            // that the function is right about ordinary textures too.
            ("240SX_BADGING", 0xB3DC_27AB),
            ("240SX_MISC", 0x039C_BE0B),
        ] {
            assert_eq!(bstring_hash(name), hash, "{name}");
        }
    }

    /// The placeholders' hashes as the solids carry them (`NEON.md` B.3), and
    /// what each binds: the Corolla's stock tail lamp's `BRAKELIGHT` runs sit
    /// on `BRAKELIGHT_LEFT` and take the lamp art `_OFF`, which its pack
    /// ships, not the `_GLASS_OFF` it does not (item 134).
    #[test]
    fn a_lamp_placeholder_binds_the_originals_texture() {
        let hash = |name: &str| bstring_hash(name);
        assert_eq!(hash("HEADLIGHT_LEFT"), 0xA7E6_EA53);
        assert_eq!(hash("HEADLIGHT_RIGHT"), 0xA532_FC46);
        assert_eq!(hash("HEADLIGHT_GLASS_LEFT"), 0x267D_188C);
        assert_eq!(hash("HEADLIGHT_GLASS_RIGHT"), 0xF68E_F19F);
        assert_eq!(hash("BRAKELIGHT_LEFT"), 0xD947_F346);
        assert_eq!(hash("BRAKELIGHT_RIGHT"), 0x02B5_2399);
        assert_eq!(hash("BRAKELIGHT_GLASS_LEFT"), 0x000B_CBBF);
        assert_eq!(hash("BRAKELIGHT_GLASS_RIGHT"), 0x01F4_0B32);
        assert_eq!(hash("BRAKELIGHT_CENTRE"), 0x3617_DCFC);
        assert_eq!(hash("BRAKELIGHT_GLASS_CENTRE"), 0x1D33_B7B5);
        assert_eq!(
            continue_hash(hash("COROLLA_KIT00_BRAKELIGHT"), "_OFF"),
            hash("COROLLA_KIT00_BRAKELIGHT_OFF")
        );
        // The Corolla's stock brake lamp, its `TEXTURE_NAME` 0xBCA7706E.
        let corolla = LampBases {
            head: None,
            brake: Some(0xBCA7_706E),
            stock: [true, true],
        };
        let off = lamp_placeholder_hash(0xD947_F346, &corolla, "COROLLA").unwrap();
        assert_eq!((off.hash, off.kind), (0xAADB_68C8, LampSlot::Off));
        let glass = lamp_placeholder_hash(0x000B_CBBF, &corolla, "COROLLA").unwrap();
        assert_eq!(glass.hash, hash("COROLLA_KIT00_BRAKELIGHT_GLASS_OFF"));
        assert_eq!(glass.off, off.hash);
        let centre = lamp_placeholder_hash(0x3617_DCFC, &corolla, "Corolla").unwrap();
        assert_eq!(
            (centre.hash, centre.kind),
            (hash("COROLLA_CENTRE_BRAKELIGHT_OFF"), LampSlot::Centre)
        );
        // The Mustang GT's SPORTGLOW, its solid clipped to
        // `MUSTANGGT_STYLE10_BRAKELIGH`, takes its attribute's base.
        let mustang = LampBases {
            head: Some(hash("MUSTANGGT_KIT00_HEADLIGHT")),
            brake: Some(hash("MUSTANGGT_STYLE10_BRAKELIGHT")),
            stock: [true, false],
        };
        let lamp = lamp_placeholder_hash(0x02B5_2399, &mustang, "MUSTANGGT").unwrap();
        assert_eq!(lamp.hash, hash("MUSTANGGT_STYLE10_BRAKELIGHT_OFF"));
        assert!(!lamp.stock);
        let head = lamp_placeholder_hash(0xA7E6_EA53, &mustang, "MUSTANGGT").unwrap();
        assert_eq!(head.hash, hash("MUSTANGGT_KIT00_HEADLIGHT_OFF"));
        // No part: the lamp word itself.
        let bare = lamp_placeholder_hash(0xA7E6_EA53, &LampBases::default(), "X").unwrap();
        assert_eq!(bare.hash, hash("HEADLIGHT_OFF"));
        // Not a placeholder.
        assert_eq!(
            lamp_placeholder_hash(0x1234_5678, &mustang, "MUSTANGGT"),
            None
        );
    }

    /// The lens and the panel are different textures, and the part name plus
    /// the run's surface class is enough to tell them apart.
    #[test]
    fn a_lamp_part_resolves_both_of_its_textures() {
        let part = "240SX_KIT00_BRAKELIGHT_A";
        let glass = lamp_texture_name(part, SurfaceClass::Lamp).expect("glass");
        let panel = lamp_texture_name(part, SurfaceClass::Plain).expect("panel");
        assert_eq!(glass, "240SX_KIT00_BRAKELIGHT_GLASS_OFF");
        assert_eq!(panel, "240SX_KIT00_BRAKELIGHT_OFF");
        assert_eq!(bstring_hash(&glass), 0xC94C_DE16);
        assert_eq!(bstring_hash(&panel), 0x56CE_1F7D);
    }

    fn sheet(colours: &[[u8; 3]], pixels: usize) -> Vec<u8> {
        (0..pixels)
            .flat_map(|i| {
                let c = colours[i % colours.len()];
                [c[0], c[1], c[2], 255]
            })
            .collect()
    }

    /// The brake light's `_GLASS_OFF` is a tint sheet, not a lens, and this is
    /// the test that says which is which. The numbers are the 240SX's own: its
    /// headlight glass holds 264 distinct colours and its brake glass holds 5,
    /// 2,048 of whose 2,052 pixels are the same pure black.
    #[test]
    fn a_flat_sheet_is_not_an_image_and_a_lens_is() {
        assert!(!carries_an_image(&sheet(&[[0, 0, 0]], 2048)));
        assert!(!carries_an_image(&sheet(
            &[
                [0, 0, 0],
                [0x52, 0x47, 0x42],
                [0x40, 0, 0],
                [0x20, 0, 0],
                [0, 1, 0]
            ],
            2052
        )));
        let lens = (0..4096)
            .flat_map(|i| {
                let level = (i % 256) as u8;
                [level, level, level, 221]
            })
            .collect::<Vec<_>>();
        assert!(carries_an_image(&lens));
    }

    /// Alpha is not an image. The brake glass's uniform 119 is exactly the
    /// kind of detail that would make a tint sheet look like art if the count
    /// took all four channels.
    #[test]
    fn varying_alpha_alone_does_not_make_an_image() {
        let ramped_alpha = (0..1024)
            .flat_map(|i| [0u8, 0, 0, (i % 256) as u8])
            .collect::<Vec<_>>();
        assert!(!carries_an_image(&ramped_alpha));
    }

    /// An empty or truncated buffer is not an image, and does not panic.
    #[test]
    fn no_pixels_at_all_is_not_an_image() {
        assert!(!carries_an_image(&[]));
        assert!(!carries_an_image(&[255, 0, 0]));
    }

    /// Both headlights share one texture, which names neither side, so the
    /// side has to come off the part name.
    #[test]
    fn the_two_headlights_share_one_texture() {
        let left = lamp_texture_name("240SX_KIT00_HEADLIGHT_LEFT_A", SurfaceClass::Lamp);
        let right = lamp_texture_name("240SX_KIT00_HEADLIGHT_RIGHT_A", SurfaceClass::Lamp);
        assert_eq!(left, right);
        assert_eq!(left.as_deref(), Some("240SX_KIT00_HEADLIGHT_GLASS_OFF"));
        assert_eq!(
            bstring_hash(&left.expect("left")),
            0xAAE1_7C63,
            "and it is the one in the pack"
        );
    }

    /// The lens texture goes on the lens and nothing else.
    ///
    /// This shipped in v46 handing `_GLASS_OFF` to every surface classed
    /// `Lamp`, and the two untabled headlight materials were classed that
    /// way, so the whole shell wore the fluted, alpha-221 lens. It also made
    /// the two sides differ, because the 240SX's left headlight carries a
    /// 27-index `0x9C645529` run that the right one does not.
    #[test]
    fn the_shell_of_a_lamp_does_not_wear_the_lens() {
        for hash in [0xF7FC_7674u32, 0x9C64_5529] {
            assert_eq!(
                untabled_class(hash),
                Some(SurfaceClass::LampReflector),
                "0x{hash:08X}"
            );
        }
        let part = "240SX_KIT00_HEADLIGHT_LEFT_A";
        assert_eq!(
            lamp_texture_name(part, SurfaceClass::LampReflector).as_deref(),
            Some("240SX_KIT00_HEADLIGHT_OFF")
        );
        assert_eq!(
            lamp_texture_name(part, SurfaceClass::Lamp).as_deref(),
            Some("240SX_KIT00_HEADLIGHT_GLASS_OFF")
        );
    }

    /// Body paint reaching into a lamp part keeps the body's colour.
    ///
    /// `0xD6D6080A` is a 120-index run inside each of the 240SX's headlights,
    /// the painted lip around the unit. It is untextured on all 34 cars that
    /// carry it, its UVs are a speck 0.008 wide, and on this car that speck
    /// lands on pure black in `240SX_KIT00_HEADLIGHT_OFF`, so binding it
    /// painted the lip black.
    #[test]
    fn body_paint_inside_a_lamp_part_takes_no_lamp_texture() {
        assert_eq!(untabled_class(0xD6D6_080A), Some(SurfaceClass::Paint));
        for part in [
            "240SX_KIT00_HEADLIGHT_LEFT_A",
            "240SX_KIT00_HEADLIGHT_RIGHT_A",
            "240SX_KIT00_BRAKELIGHT_A",
        ] {
            assert!(
                lamp_texture_name(part, SurfaceClass::Paint).is_none(),
                "{part}"
            );
            assert!(
                lamp_texture_name(part, SurfaceClass::Tyre).is_none(),
                "{part}"
            );
        }
    }

    /// The chrome ring keeps its binding. Its whole run is one UV,
    /// `(0.061, 0.062)`, which lands inside the grey swatch in the corner of
    /// the shell texture: it is a palette lookup, not a mapping.
    #[test]
    fn the_chrome_ring_still_point_samples_the_shell() {
        assert_eq!(
            lamp_texture_name("240SX_KIT00_HEADLIGHT_LEFT_A", SurfaceClass::Chrome).as_deref(),
            Some("240SX_KIT00_HEADLIGHT_OFF")
        );
    }

    /// Every way the disk truncates a lamp part's name lands on the same
    /// texture.
    ///
    /// The first two entries are the 240SX's headlights **exactly as the
    /// shipping geometry spells them**, cut at 27 characters. The trailing
    /// underscore on the left is what broke v46: the rule stripped suffixes,
    /// `_LEFT` no longer matched, and the left headlight asked for
    /// `240SX_KIT00_HEADLIGHT_LEFT_GLASS_OFF` while the right asked for the
    /// texture that exists. The rest are the other truncations the census
    /// found over all 63 cars.
    #[test]
    fn every_truncation_of_a_lamp_name_lands_on_one_texture() {
        for part in [
            "240SX_KIT00_HEADLIGHT_LEFT_",
            "240SX_KIT00_HEADLIGHT_RIGHT",
            "240SX_KIT00_HEADLIGHT_RIGHT_A",
            "240SX_KIT00_HEADLIGHT_RIGHT_B",
            "240SX_KIT00_HEADLIGHT_RIGHT_C",
            "240SX_KIT00_HEADLIGHT_LEFT_A",
            "240SX_KIT00_HEADLIGHT_L",
            "240SX_KIT00_HEADLIGHT_LEF",
            "240SX_KIT00_HEADLIGHT_RIGH",
            "240SX_KIT00_HEADLIGHT_",
            "240SX_KIT00_HEADLIGHT",
        ] {
            assert_eq!(
                lamp_texture_name(part, SurfaceClass::LampReflector).as_deref(),
                Some("240SX_KIT00_HEADLIGHT_OFF"),
                "{part}"
            );
            assert_eq!(
                lamp_texture_name(part, SurfaceClass::Lamp).as_deref(),
                Some("240SX_KIT00_HEADLIGHT_GLASS_OFF"),
                "{part}"
            );
        }
    }

    /// The half of a split tail light that rides on the boot lid shares the
    /// cluster's texture. The CIVIC, GOLF and RX7 carry 40 of these, and the
    /// truncation cuts them at `_TR`, `_TRUN` and `_TRUNK` indifferently.
    #[test]
    fn the_trunk_half_of_a_tail_light_shares_the_cluster_texture() {
        for part in [
            "CIVIC_KIT00_BRAKELIGHT_TRUN",
            "CIVIC_KIT00_BRAKELIGHT_TR",
            "CIVIC_KIT00_BRAKELIGHT_TRUNK",
            "CIVIC_KIT00_BRAKELIGHT_A",
        ] {
            assert_eq!(
                lamp_texture_name(part, SurfaceClass::LampReflector).as_deref(),
                Some("CIVIC_KIT00_BRAKELIGHT_OFF"),
                "{part}"
            );
        }
    }

    /// Anything that is not a lamp gets nothing, so this cannot invent a
    /// texture for a door.
    #[test]
    fn only_lamps_get_a_name() {
        assert!(lamp_texture_name("240SX_KIT00_DOOR_LEFT_A", SurfaceClass::Paint).is_none());
        assert!(lamp_texture_name("240SX_BASE_A", SurfaceClass::Paint).is_none());
        assert!(lamp_texture_name("", SurfaceClass::Lamp).is_none());
    }

    /// The scheme has to work for another car, or it is a 240SX coincidence.
    #[test]
    fn the_scheme_is_not_specific_to_one_car() {
        assert_eq!(
            lamp_texture_name("SUPRA_KIT00_BRAKELIGHT_A", SurfaceClass::Lamp).as_deref(),
            Some("SUPRA_KIT00_BRAKELIGHT_GLASS_OFF")
        );
    }
}

#[cfg(test)]
mod shading_tests {
    use super::*;

    /// A face lying flat, normal straight up into the key.
    const FLAT: [[f32; 3]; 3] = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
    /// A face standing on edge, normal across the key.
    const EDGE_ON: [[f32; 3]; 3] = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];

    const SILVER: [u8; 3] = [188, 192, 198];

    /// The defect this replaces: the old model floored every face at 0.32 and
    /// took `abs()` of the diffuse, so nothing on the car was ever dark. A
    /// panel edge-on to the key must now be clearly darker than one facing it.
    #[test]
    fn a_face_edge_on_to_the_key_is_much_darker_than_one_facing_it() {
        let lit = shade_car(FLAT, SILVER, SurfaceClass::Paint);
        let dark = shade_car(EDGE_ON, SILVER, SurfaceClass::Paint);
        assert!(
            lit[0] > dark[0] * 2,
            "facing {lit:?} is not far brighter than edge-on {dark:?}"
        );
    }

    /// And the washed-out half: a lit silver panel must stop short of white,
    /// or the badging on it has nothing to read against.
    #[test]
    fn lit_silver_is_not_nearly_white() {
        let lit = shade_car(FLAT, SILVER, SurfaceClass::Paint);
        for channel in lit {
            assert!(channel < 170, "silver came back at {lit:?}, too bright");
        }
    }

    /// Rubber stays dark whichever way it faces, and is always darker than
    /// paint on the same face. A tyre that reads as light grey is the single
    /// most obvious thing wrong with a car at night.
    #[test]
    fn rubber_is_always_darker_than_paint() {
        for face in [FLAT, EDGE_ON] {
            let tyre = shade_car(face, SILVER, SurfaceClass::Tyre);
            let paint = shade_car(face, SILVER, SurfaceClass::Paint);
            assert!(tyre[0] < paint[0], "tyre {tyre:?} vs paint {paint:?}");
            assert!(tyre[0] < 90, "tyre is too bright at {tyre:?}");
        }
    }

    /// A lens keeps most of its colour with the lamp off, because the
    /// additive pass adds the lit part rather than replacing this.
    #[test]
    fn a_lamp_lens_stays_readable_unlit() {
        let unlit = shade_car(EDGE_ON, [200, 40, 40], SurfaceClass::Lamp);
        assert!(unlit[0] > 80, "an unlit lens went black at {unlit:?}");
    }

    /// Degenerate geometry must not divide by zero or brighten anything.
    #[test]
    fn a_degenerate_face_falls_back_to_ambient() {
        let zero = [[1.0, 2.0, 3.0]; 3];
        let shaded = shade_car(zero, SILVER, SurfaceClass::Paint);
        let ambient = SurfaceClass::Paint.response().ambient;
        assert_eq!(shaded[0], (188.0 * ambient) as u8);
    }

    /// The key is nearly vertical so that a car turning does not drag its own
    /// lighting round with it. If someone gives it a large lateral component
    /// again, the shading is welded to the body.
    #[test]
    fn the_key_light_is_dominantly_vertical() {
        let horizontal =
            (CAR_KEY_LIGHT[0] * CAR_KEY_LIGHT[0] + CAR_KEY_LIGHT[1] * CAR_KEY_LIGHT[1]).sqrt();
        assert!(
            CAR_KEY_LIGHT[2] > horizontal * 4.0,
            "the key light has too much horizontal in it: {CAR_KEY_LIGHT:?}"
        );
        let length = (CAR_KEY_LIGHT[0] * CAR_KEY_LIGHT[0]
            + CAR_KEY_LIGHT[1] * CAR_KEY_LIGHT[1]
            + CAR_KEY_LIGHT[2] * CAR_KEY_LIGHT[2])
            .sqrt();
        assert!(
            (length - 1.0).abs() < 1e-3,
            "the key light is not a unit vector"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::Path;

    fn bundle() -> Option<Vec<u8>> {
        for path in ["../nfsu2/GLOBAL/GLOBALB.BUN"] {
            if Path::new(path).exists() {
                if let Ok(bytes) = fs::read(path) {
                    return Some(bytes);
                }
            }
        }
        None
    }

    /// The hashes the runtime could not resolve, and what they actually are.
    /// Every one of these was reported as a missing texture.
    #[test]
    fn the_unresolvable_texture_hashes_are_named_materials() {
        let Some(bundle) = bundle() else { return };
        let table = parse_material_table(&bundle);
        assert!(table.len() > 150, "only {} materials parsed", table.len());
        for (hash, want) in [
            (0xA634_8EE3u32, "HEADLIGHTGLASS"),
            (0xB51B_3ACF, "HEADLIGHTREFLECTOR"),
            (0xD795_97D6, "BRAKELIGHTGLASS"),
            (0x05BC_3A3C, "BRAKELIGHT"),
            (0x471A_1DCA, "WINDSHIELD"),
            (0x5494_9AFD, "CHROME"),
            (0x7874_3CA1, "RUBBER"),
            (0x2271_9FA9, "MAGSILVER"),
            (0x93C0_EAF6, "METPAINTSILVER"),
            (0x02A0_5578, "DECAL"),
            (0x3ED7_0C43, "WINDOWMASK"),
        ] {
            let found = table.iter().find(|material| material.hash == hash);
            assert_eq!(
                found.map(|material| material.name.as_str()),
                Some(want),
                "0x{hash:08X} should be {want}"
            );
        }
    }

    /// The classification has to send each surface somewhere sensible, and
    /// the ordering inside `classify` is load-bearing: `HEADLIGHTGLASS` is a
    /// lamp, not glass.
    #[test]
    fn surfaces_classify_the_way_the_names_say() {
        for (name, want) in [
            ("METPAINTSILVER", SurfaceClass::Paint),
            ("CUSTOMPAINT_7", SurfaceClass::Paint),
            ("WINDSHIELD", SurfaceClass::Glass),
            ("WINDSHIELD_TINT_L2_BLUE", SurfaceClass::Glass),
            ("WINDOWMASK", SurfaceClass::Glass),
            ("TRAFFICWINDOWS", SurfaceClass::Glass),
            ("HEADLIGHTGLASS", SurfaceClass::Lamp),
            ("BRAKELIGHTGLASS", SurfaceClass::Lamp),
            ("BRAKELIGHT", SurfaceClass::Lamp),
            ("HEADLIGHTREFLECTOR", SurfaceClass::LampReflector),
            ("CHROME", SurfaceClass::Chrome),
            ("MIRROR", SurfaceClass::Chrome),
            ("MAGCHROME", SurfaceClass::Chrome),
            ("RUBBER", SurfaceClass::Tyre),
            ("DULLPLASTIC", SurfaceClass::Plain),
            ("INTERIOR", SurfaceClass::Plain),
            ("BOTTOM", SurfaceClass::Plain),
        ] {
            assert_eq!(classify(name), want, "{name}");
        }
    }

    /// Nothing in the shipped table may classify as something it obviously is
    /// not, and the paint and glass families have to be found in full.
    #[test]
    fn the_whole_shipped_table_classifies_without_surprises() {
        let Some(bundle) = bundle() else { return };
        let table = parse_material_table(&bundle);
        let count = |want: SurfaceClass| {
            table
                .iter()
                .filter(|material| material.class() == want)
                .count()
        };
        assert!(count(SurfaceClass::Paint) > 50, "the paint family is large");
        assert!(
            count(SurfaceClass::Glass) > 30,
            "there are 33 windshield tints alone"
        );
        assert!(count(SurfaceClass::Lamp) >= 3);
        assert_eq!(count(SurfaceClass::Tyre), 1, "RUBBER is the only tyre");
        for material in &table {
            assert!(!material.name.is_empty());
            assert!(material.params.iter().all(|value| value.is_finite()));
        }
    }

    /// The 240SX is car 3 and it leaves the showroom silver.
    #[test]
    fn the_240sx_ships_in_metpaintsilver() {
        let Some(bundle) = bundle() else { return };
        let paint = stock_paint_for_car(&bundle, 3).expect("car 3 has no stock paint");
        assert_eq!(paint.name, "Silver");
        let table = parse_material_table(&bundle);
        let material = table
            .iter()
            .find(|material| material.hash == paint.material)
            .expect("the stock paint hash does not resolve in the material table");
        assert_eq!(material.name, "METPAINTSILVER");
        assert_eq!(material.class(), SurfaceClass::Paint);
    }

    /// Every stock paint resolves except one, and the exception is worth
    /// keeping rather than asserting away.
    ///
    /// `0x79F61014`, "Graphite Black w/ Silver Stripe", is named by three
    /// cars and exists nowhere else: three occurrences in `GLOBALB.BUN`, all
    /// of them in this table, and nothing in the material table carries it. A
    /// stripe is a livery rather than a paint, so it presumably comes from the
    /// vinyl layer, and until that is decoded a car asking for it has no
    /// colour to fall back on but its own default.
    #[test]
    fn every_stock_paint_resolves_except_the_striped_one() {
        let Some(bundle) = bundle() else { return };
        let table = parse_material_table(&bundle);
        let paints = parse_stock_paints(&bundle);
        assert!(paints.len() > 100, "only {} stock paints", paints.len());

        let mut unresolved: Vec<&StockPaint> = Vec::new();
        for paint in &paints {
            if !table.iter().any(|material| material.hash == paint.material) {
                unresolved.push(paint);
            }
        }
        let names: std::collections::BTreeSet<&str> =
            unresolved.iter().map(|paint| paint.name.as_str()).collect();
        assert_eq!(
            names,
            ["Graphite Black w/ Silver Stripe"].into_iter().collect(),
            "something other than the striped livery stopped resolving"
        );
        assert_eq!(
            unresolved.len(),
            3,
            "three cars ask for the striped livery, and they are the only ones"
        );
    }

    /// The non-paint families really do carry a colour in lanes 1 to 3.
    #[test]
    fn the_diffuse_lanes_are_a_colour_on_everything_but_paint() {
        let Some(bundle) = bundle() else { return };
        let table = parse_material_table(&bundle);
        let by_name = |want: &str| table.iter().find(|m| m.name == want).cloned();

        assert_eq!(by_name("CHROME").unwrap().diffuse(), [0, 0, 0]);
        assert_eq!(by_name("DRIVER").unwrap().diffuse(), [0, 0, 0]);
        let brakes = by_name("BRAKES").unwrap().diffuse();
        assert!(
            brakes.iter().all(|c| (70..=85).contains(c)),
            "BRAKES reads 0.3 on all three lanes, so about 77: {brakes:?}"
        );
        let gray = by_name("METPAINTGRAY").unwrap().diffuse();
        assert!(
            gray.iter().all(|c| *c < 20),
            "METPAINTGRAY is 0.05: {gray:?}"
        );
    }

    /// The authored swatch covers the colour-named paints and declines the
    /// numbered slots, which carry no colour word at all.
    #[test]
    fn paint_colours_are_named_where_the_game_names_them() {
        assert_eq!(paint_colour("METPAINTSILVER"), Some([188, 192, 198]));
        assert!(paint_colour("METPAINTRED").unwrap()[0] > 120, "red is red");
        assert!(
            paint_colour("METPAINTBLUE").unwrap()[2] > 120,
            "blue is blue"
        );
        assert_eq!(paint_colour("METPAINT_17"), None);
        assert_eq!(paint_colour("CUSTOMPAINT_3"), None);
        assert_eq!(paint_colour("CHROME"), None);
    }

    /// The seven the table misses have to stay missing, or the census they
    /// were classified from no longer describes the file.
    #[test]
    fn the_untabled_materials_are_genuinely_not_in_the_table() {
        let Some(bundle) = bundle() else { return };
        let table = parse_material_table(&bundle);
        for (hash, _) in UNTABLED {
            assert!(
                !table.iter().any(|material| material.hash == hash),
                "0x{hash:08X} is in the table now, so classify it from its name"
            );
            assert!(untabled_class(hash).is_some());
        }
        // And the body paint is the one that lives in the executable.
        assert_eq!(untabled_class(0xD6D6_080A), Some(SurfaceClass::Paint));
        assert_eq!(untabled_class(0x1234_5678), None);
    }

    /// The environment maps are ordinary TPKs, not a bespoke format: a
    /// `0xB3300000` container with six textures, which are the six faces.
    #[test]
    fn the_environment_maps_are_plain_texture_packs() {
        for name in ["Showroom.bin", "ElaborareGT.bin"] {
            let mut bytes = None;
            for root in ["../nfsu2/FRONTEND/ENVMAPS"] {
                let path = format!("{root}/{name}");
                if Path::new(&path).exists() {
                    bytes = fs::read(&path).ok();
                    break;
                }
            }
            let Some(bytes) = bytes else { return };
            assert_eq!(
                le_u32(&bytes, 0),
                Some(0xB330_0000),
                "{name} is not a TPK container"
            );
            // Six faces of 256x256 RGBA8 with a full mip chain, plus a header.
            let pixels = ENVMAP_FACES * 256 * 256 * 4 * 4 / 3;
            assert_eq!(bytes.len(), pixels + 1024, "{name} is not that shape");
        }
    }
}

#[cfg(test)]
mod lzc_tests {
    use super::*;
    use std::fs;
    use std::path::Path;

    /// The runtime loads `GlobalB.lzc` for the car record. If the material
    /// table is in there too, nothing extra has to be read to paint the car.
    #[test]
    fn the_compressed_bundle_carries_the_material_table_as_well() {
        let mut raw = None;
        for path in ["../nfsu2/GLOBAL/GlobalB.lzc"] {
            if Path::new(path).exists() {
                raw = fs::read(path).ok();
                break;
            }
        }
        let Some(raw) = raw else { return };
        let Ok(bundle) = gizmo_nfs::compression::decompress(&raw) else {
            return;
        };
        let table = parse_material_table(&bundle);
        assert!(
            table.len() > 150,
            "GlobalB.lzc yields only {} materials",
            table.len()
        );
        assert!(table.iter().any(|m| m.name == "METPAINTSILVER"));
        assert!(stock_paint_for_car(&bundle, 3).is_some());
    }

    /// The two headlights come out of the shipping geometry wearing the same
    /// textures on the same surfaces.
    ///
    /// Reported from the hardware as "one is different from the other". The
    /// parts really are asymmetric - five material runs on the left against
    /// four on the right, because `0xF7FC7674`'s 210 indices are split 183/27
    /// with `0x9C645529` on the left only - and both of those materials were
    /// classed `Lamp`, so the extra run pulled the lens texture over a third
    /// of the left shell and over none of the right. They are the shell on
    /// both sides now, so the split stops showing.
    #[test]
    fn the_two_headlights_resolve_to_the_same_textures() {
        let first = |paths: [&str; 1]| {
            paths
                .iter()
                .find(|path| Path::new(path).exists())
                .and_then(|path| fs::read(path).ok())
        };
        let Some(bundle) = first(["../nfsu2/GLOBAL/GLOBALB.BUN"]) else {
            return;
        };
        let Some(geometry) = first(["../nfsu2/CARS/240SX/GEOMETRY.BIN"]) else {
            return;
        };
        let Ok(parts) = gizmo_nfs::parse_geometry(&geometry) else {
            return;
        };
        let table = parse_material_table(&bundle);

        // What each side asks the pack for, one entry per material run.
        let side = |want: &str| {
            let part = parts
                .iter()
                .find(|part| part.name.to_ascii_uppercase().contains(want))
                .unwrap_or_else(|| panic!("no {want} part"));
            part.materials
                .iter()
                .map(|material| {
                    let class = table
                        .iter()
                        .find(|row| row.hash == material.shader.0)
                        .map(CarMaterial::class)
                        .or_else(|| untabled_class(material.shader.0))
                        .unwrap_or_default();
                    lamp_texture_name(&part.name, class)
                })
                .collect::<std::collections::BTreeSet<_>>()
        };

        let left = side("KIT00_HEADLIGHT_LEFT");
        let right = side("KIT00_HEADLIGHT_RIGHT");
        assert_eq!(left, right, "the headlights ask for different textures");
        assert!(
            left.contains(&Some("240SX_KIT00_HEADLIGHT_OFF".to_string())),
            "the shell is unbound: {left:?}"
        );
        assert!(
            left.contains(&Some("240SX_KIT00_HEADLIGHT_GLASS_OFF".to_string())),
            "the lens is unbound: {left:?}"
        );
        // And the painted lip asks for nothing.
        assert!(left.contains(&None), "the paint run was bound: {left:?}");
    }
}

#[cfg(test)]
mod glass_alpha_tests {
    use super::*;

    /// The skin is gloss whatever its texels; a texture with one texel under
    /// 255 is coverage; a whole one is whole.
    #[test]
    fn a_texture_s_alpha_is_read_from_its_texels() {
        let gloss = [116, 114, 112, 128].repeat(4);
        assert_eq!(texture_alpha(SKIN_MAIN, &gloss), TextureAlpha::Gloss);
        assert_eq!(texture_alpha(0x1234_5678, &gloss), TextureAlpha::Coverage);
        let mut rim = [200, 200, 200, 255].repeat(4);
        assert_eq!(texture_alpha(0x1234_5678, &rim), TextureAlpha::Whole);
        rim[7] = 0;
        assert_eq!(texture_alpha(0x1234_5678, &rim), TextureAlpha::Coverage);
        // The pack's blend byte decides before the texels: a lamp's glass
        // sheet is added, whole or not; blend 0 leaves it to the texels.
        let added = |rgba: &[u8], blend| texture_alpha_in_pack(0x1234_5678, rgba, Some(blend));
        assert_eq!(added(&rim, 2), TextureAlpha::Added);
        assert_eq!(added(&[0, 0, 0, 255].repeat(4), 2), TextureAlpha::Added);
        assert_eq!(added(&rim, 1), TextureAlpha::Over);
        assert_eq!(added(&rim, 0), TextureAlpha::Coverage);
        assert_eq!(added(&[0, 0, 0, 255].repeat(4), 0), TextureAlpha::Whole);
        assert_eq!(
            texture_alpha_in_pack(SKIN_MAIN, &gloss, Some(0)),
            TextureAlpha::Gloss
        );
    }

    /// The original's ends: 253 face-on, 78 edge-on, of 255.
    #[test]
    fn the_glass_fades_with_the_viewing_angle() {
        assert_eq!((glass_alpha(1.0) * 255.0).round(), 253.0);
        assert_eq!((glass_alpha(0.0) * 255.0).round(), 78.0);
        assert!(glass_alpha(0.5) > glass_alpha(0.2));
    }

    /// Glass is the only untextured car surface that blends, and everything
    /// else has to stay fully opaque: an alpha under 255 on paint or chrome
    /// would make the body see-through, which is what the old blanket 255 was
    /// protecting against.
    #[test]
    fn only_glass_is_translucent() {
        assert_eq!(surface_alpha(SurfaceClass::Glass), GLASS_ALPHA);
        assert!(GLASS_ALPHA < 255, "glass must blend to be glass");
        assert!(GLASS_ALPHA > 64, "a window is not a hole");
        for surface in [
            SurfaceClass::Paint,
            SurfaceClass::Lamp,
            SurfaceClass::LampReflector,
            SurfaceClass::Chrome,
            SurfaceClass::Tyre,
            SurfaceClass::Plain,
        ] {
            assert_eq!(surface_alpha(surface), 255, "{surface:?} should be opaque");
        }
    }

    /// And the material names the game ships still land on `Glass`, because
    /// the alpha is worth nothing if the classification moves under it.
    #[test]
    fn the_shipped_window_materials_are_still_glass() {
        assert_eq!(classify("WINDSHIELD"), SurfaceClass::Glass);
        assert_eq!(classify("WINDOW"), SurfaceClass::Glass);
        assert_eq!(classify("WINDOWTINT"), SurfaceClass::Glass);
        assert_eq!(classify("HEADLIGHTGLASS"), SurfaceClass::Lamp);
    }
}
