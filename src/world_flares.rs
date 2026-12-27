//! The lamp coronas (item 30): the glow on every street lamp, read out of
//! `STREAML4RA.BUN` and drawn the way `0x490920` draws them.
//!
//! **Where they are.** Each streamed section carries a `0x80135100`
//! container: a `0x135101` header (version 3, the count at `+0x50`, the
//! section number at `+0x54`) and a `0x135102` run of `0x30`-byte flares,
//! `+0x10` position, `+0x20` direction, `+0x2C` type and `+0x2D` flags
//! (loader `0x48E0EB`). 2,121 over the map, all type 9, 2,094 of them within
//! a metre of a `0x135003` lamp; not the lamp table itself.
//!
//! **How they are drawn** (`0x490920`, the main view's pass `0x491860`): a
//! quad facing the camera, additive, depth tested and not depth written,
//! never occluded otherwise. Each type is one or two layers of the table at
//! `0x7F3CC8` (below). A layer's half-size is its size at the flare's
//! intensity times `depth / H` clamped to the layer's scale range, where `H`
//! is the view's pixel scale (`eView+0xC`, which the scenery culler copies to
//! compute pixel sizes): so a flare holds its size in pixels near to and
//! grows no bigger than the clamp's metres far off. The quad is pulled
//! towards the camera by the layer's pull, and fades out on the squared
//! distance between `0x78D798` and `0x78D79C`, 179 to 200 m. The colour is
//! the layer's times the intensity and the alpha twice the layer's times the
//! intensity and the fade, capped at 255.
//!
//! The type table and those constants exist only in `SPEED2.EXE`'s `.data`; the
//! executable is canon (a ruling of 2026-09-24).

/// One flare out of a section.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flare {
    pub position: [f32; 3],
    pub direction: [f32; 3],
    /// Index into [`TYPES`].
    pub kind: i8,
    /// Bit 4: directional, the intensity falls off away from `direction`.
    /// Bit 1: the same, either way along it. Bit 2: set on every world lamp
    /// and read by nothing in the draw.
    pub flags: i8,
}

/// One layer of a flare type: eleven words of the table at `0x7F3CC8`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlareLayer {
    /// Half-size at intensity 0 and 1, in the view's pixels.
    pub size: [f32; 2],
    pub color: [f32; 3],
    pub alpha: f32,
    /// The directional falloff's exponent.
    pub exponent: f32,
    /// Metres the quad is pulled towards the camera.
    pub pull: f32,
    /// The clamp on `depth / H`.
    pub scale: [f32; 2],
    /// `0` `HEADLIGHTFLAREINNER`, `1` `HEADLIGHTFLAREOUTER`, `2`
    /// `HEADLIGHTGLOW`, all in `GLOBALB.BUN`.
    pub texture: u8,
}

const fn layer(
    size: [f32; 2],
    color: [f32; 3],
    alpha: f32,
    exponent: f32,
    pull: f32,
    scale: [f32; 2],
    texture: u8,
) -> FlareLayer {
    FlareLayer {
        size,
        color,
        alpha,
        exponent,
        pull,
        scale,
        texture,
    }
}

const HEADLIGHT_INNER: FlareLayer = layer(
    [0.0, 64.0],
    [100.0, 120.0, 170.0],
    80.0,
    1.45,
    0.8,
    [0.01, 0.048],
    0,
);
const HEADLIGHT_OUTER: FlareLayer = layer(
    [28.0, 28.0],
    [100.0, 120.0, 140.0],
    20.0,
    3.0,
    0.8,
    [0.01, 0.015],
    1,
);

/// The table at `0x7F3CC8`, fifteen types of up to two layers, as
/// `tools/research-anim-light/flaretypes.py` reads it.
pub const TYPES: [&[FlareLayer]; 15] = [
    &[HEADLIGHT_INNER, HEADLIGHT_OUTER],
    &[layer(
        [20.0, 30.0],
        [128.0, 25.0, 25.0],
        120.0,
        0.45,
        0.2,
        [0.01, 0.03],
        2,
    )],
    &[layer(
        [20.0, 20.0],
        [255.0, 255.0, 255.0],
        128.0,
        1.2,
        0.2,
        [0.005, 0.01],
        2,
    )],
    &[layer(
        [20.0, 20.0],
        [128.0, 128.0, 128.0],
        128.0,
        1.0,
        0.2,
        [0.005, 0.01],
        2,
    )],
    &[layer(
        [30.0, 40.0],
        [128.0, 64.0, 64.0],
        128.0,
        1.0,
        1.0,
        [0.01, 0.02],
        0,
    )],
    &[layer(
        [30.0, 40.0],
        [64.0, 64.0, 128.0],
        128.0,
        1.0,
        1.0,
        [0.01, 0.02],
        0,
    )],
    &[layer(
        [30.0, 40.0],
        [128.0, 128.0, 128.0],
        128.0,
        1.0,
        1.0,
        [0.01, 0.02],
        0,
    )],
    &[HEADLIGHT_INNER, HEADLIGHT_OUTER],
    &[HEADLIGHT_INNER, HEADLIGHT_OUTER],
    // The world's lamps.
    &[layer(
        [30.0, 30.0],
        [110.0, 100.0, 75.0],
        110.0,
        1.0,
        4.0,
        [0.001, 0.1],
        2,
    )],
    &[layer(
        [10.0, 10.0],
        [110.0, 75.0, 0.0],
        150.0,
        1.0,
        2.7,
        [0.001, 0.1],
        2,
    )],
    &[layer(
        [10.0, 10.0],
        [110.0, 0.0, 0.0],
        150.0,
        1.0,
        4.0,
        [0.001, 0.1],
        2,
    )],
    &[layer(
        [10.0, 10.0],
        [0.0, 0.0, 120.0],
        150.0,
        1.0,
        4.0,
        [0.001, 0.1],
        2,
    )],
    &[layer(
        [30.0, 30.0],
        [110.0, 75.0, 0.0],
        150.0,
        1.0,
        4.0,
        [0.001, 0.1],
        2,
    )],
    &[layer(
        [1.0, 10.0],
        [105.0, 26.0, 0.0],
        70.0,
        1.0,
        1.0,
        [0.07, 0.07],
        2,
    )],
];

/// The headlamps' inner layer in the rearview mirror (`0x61AE90` for view
/// 3): its sizes times 2.7 (`0x7A6764`) and its exponent times 0.75
/// (`0x7A6760`), so what follows shows its lamps in the small picture.
const HEADLIGHT_INNER_MIRROR: FlareLayer = layer(
    [0.0, 64.0 * 2.7],
    HEADLIGHT_INNER.color,
    HEADLIGHT_INNER.alpha,
    1.45 * 0.75,
    HEADLIGHT_INNER.pull,
    HEADLIGHT_INNER.scale,
    HEADLIGHT_INNER.texture,
);

/// [`layers`] as the rearview mirror draws them: the headlamps' own inner
/// layer ([`HEADLIGHT_INNER_MIRROR`]), every other the main view's.
pub fn mirror_layers(kind: i8) -> &'static [FlareLayer] {
    const HEADLIGHT: &[FlareLayer] = &[HEADLIGHT_INNER_MIRROR, HEADLIGHT_OUTER];
    if kind == 0 {
        HEADLIGHT
    } else {
        layers(kind)
    }
}

/// The squared distances a cube face's lamps fade over (`0x490920` mode 1,
/// `0x78D7A8`, `0x78D7AC`): 62.45 to 63.25 m (item 14).
pub const FADE_SQUARED_CUBE: [f32; 2] = [3_900.0, 4_000.0];

/// A cube face's `H` (`0x5C7EC0` for a view past 15: `256 / tan(45`
/// degrees`)`).
pub const CUBE_PIXEL_SCALE: f32 = 256.0;

/// How a cube face draws a flare (`0x5CACE5..0x5CAE0C`): the sections'
/// lamps by `0x491860(face, 1)`, mode 1; pool 1, the traffic lights (kind
/// 13) the main view's walk registered and the flag girls' flares (14), by
/// `0x494270(face, 0, 4)`, mode 3; never the reflectors (10 to 12), which
/// pool 0 holds (`0x5D686D..0x5D688F`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CubeDraw {
    Lamp,
    Pooled,
}

pub fn cube_draw(kind: i8) -> Option<CubeDraw> {
    match kind {
        0..=9 => Some(CubeDraw::Lamp),
        13 | 14 => Some(CubeDraw::Pooled),
        _ => None,
    }
}

/// `0x490920` mode 1 for a cube face's lamp: faded over
/// [`FADE_SQUARED_CUBE`], and with no direction (`0x487120` never runs in
/// mode 1, so a directional flare's facing is 0); `pixel_scale` the faces'
/// [`CUBE_PIXEL_SCALE`] over the menu's flare size.
pub fn evaluate_cube_lamp(
    flare: &Flare,
    layer: &FlareLayer,
    eye: [f32; 3],
    forward: [f32; 3],
    pixel_scale: f32,
    intensity: f32,
) -> Option<FlareQuad> {
    let flat = Flare {
        direction: [0.0; 3],
        ..*flare
    };
    evaluate_window(
        &flat,
        layer,
        eye,
        forward,
        pixel_scale,
        intensity,
        None,
        FADE_SQUARED_CUBE,
    )
}

/// The squared distances the main view's flares fade over, `0x78D798` and
/// `0x78D79C`: 179 to 200 m.
pub const FADE_SQUARED: [f32; 2] = [32_000.0, 40_000.0];

/// The view's pixel scale over `tan(fov_y / 2)`. The original's `H`
/// (`eView+0xC`) is `256 / tan(F / 2)` with `F` the camera's own field of
/// view, written for every view every frame by `0x5C7EC0`
/// (`tools/research-run41-42/REPORT.md` 1.1); `F` is horizontal before a
/// 1.1 widening and the vertical follows the aspect, so at 4:3 this matches
/// it to 0.3%, and no screen resolution enters it. `0x7F3D50`'s 240, which
/// this was once read from, is only the corona's screen roll's.
pub const VIRTUAL_HALF_HEIGHT: f32 = 240.0;

/// The layers of a flare's type; none for a type past the table.
pub fn layers(kind: i8) -> &'static [FlareLayer] {
    usize::try_from(kind)
        .ok()
        .and_then(|index| TYPES.get(index).copied())
        .unwrap_or(&[])
}

/// The view's pixel scale for a vertical field of view, in radians.
pub fn pixel_scale(fov_y: f32) -> f32 {
    VIRTUAL_HALF_HEIGHT / (fov_y * 0.5).tan().max(1e-3)
}

/// One layer of one flare, ready to draw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlareQuad {
    pub center: [f32; 3],
    pub half_size: f32,
    /// The up axis's scale over `half_size`: 1, but for the road
    /// reflection's coronas ([`evaluate_reflected`]).
    pub stretch: f32,
    pub color: [u8; 3],
    pub alpha: u8,
    pub texture: u8,
}

impl FlareQuad {
    /// What the original adds, as a colour for a ONE/ONE draw at the world's
    /// tint scale of 2. It draws the flare in `IDI_WORLDNODEPTH_FX`, which
    /// doubles the colour, at SRCALPHA/ONE (the texture's blend byte 2), so
    /// the vertex alpha - the fade and the intensity - scales what is added;
    /// the runtime's additive blend is ONE/ONE and discards alpha, so it goes
    /// into the colour, with the texture premultiplied at upload
    /// (`world_texture_decode::find_premultiplied_in_packs`), and the draw's
    /// tint scale does the doubling, uncapped. `glow` is the menu's "Lamp
    /// glow", 1.0 the original's. Run 0041's research
    /// (`tools/research-run41-42/REPORT.md` 1.4-1.6): a near world lamp adds
    /// (190, 173, 129), where v54 added (110, 100, 75) and never faded.
    pub fn additive_colour(&self, glow: f32) -> [u8; 3] {
        let alpha = f32::from(self.alpha) / 255.0;
        self.color.map(|channel| {
            (f32::from(channel) * alpha * glow.max(0.0))
                .round()
                .clamp(0.0, 255.0) as u8
        })
    }
}

/// `0x490920` for one layer of one flare in the main view: `None` past the
/// fade, behind the camera, or of no size. A world lamp's intensity is 1.
pub fn evaluate(
    flare: &Flare,
    layer: &FlareLayer,
    eye: [f32; 3],
    forward: [f32; 3],
    pixel_scale: f32,
) -> Option<FlareQuad> {
    evaluate_at(flare, layer, eye, forward, pixel_scale, 1.0)
}

/// The texture names of [`FlareLayer::texture`]'s slots, out of the hashes
/// at `0x7F39CC`, all in `GLOBALB.BUN`.
pub const TEXTURES: [&str; 3] = [
    "HEADLIGHTFLAREINNER",
    "HEADLIGHTFLAREOUTER",
    "HEADLIGHTGLOW",
];

/// A flare's flag for a directional one: its intensity falls off away from
/// its direction.
pub const DIRECTIONAL: i8 = 0x4;

/// The car's own flares, `0x6204D0`: one per lamp marker on the fitted
/// parts, the marker's seat as its place and its frame's third row as its
/// direction, flagged [`DIRECTIONAL`]. Returns the type and this frame's
/// intensity for a marker's name hash (`0x615630`): the headlamps 1 while
/// they are on, the tail lamps 0.85 and 1 under the brake, the centre brake
/// lamp only under the brake. `CENTRE_HEADLIGHT` makes a flare the draw
/// never lights, so it is left out.
pub fn car_lamp(hash: u32, headlights: bool, braking: bool) -> Option<(i8, f32)> {
    const LEFT_HEADLIGHT: u32 = 0x9DB9_0133;
    const RIGHT_HEADLIGHT: u32 = 0xD090_91C6;
    const LEFT_BRAKELIGHT: u32 = 0x31A6_6786;
    const RIGHT_BRAKELIGHT: u32 = 0xBF70_0A79;
    const CENTRE_BRAKELIGHT: u32 = 0xA2A2_FC7C;
    match hash {
        LEFT_HEADLIGHT | RIGHT_HEADLIGHT => headlights.then_some((0, 1.0)),
        LEFT_BRAKELIGHT | RIGHT_BRAKELIGHT => Some((1, if braking { 1.0 } else { 0.85 })),
        CENTRE_BRAKELIGHT => braking.then_some((1, 1.0)),
        _ => None,
    }
}

/// [`evaluate`] at an intensity, 0 to 1: a car lamp's (`0x615630`).
pub fn evaluate_at(
    flare: &Flare,
    layer: &FlareLayer,
    eye: [f32; 3],
    forward: [f32; 3],
    pixel_scale: f32,
    intensity: f32,
) -> Option<FlareQuad> {
    evaluate_in(flare, layer, eye, forward, pixel_scale, intensity, None)
}

/// `0x7F39A4`, `0x7F39A8`: the road reflection's corona stretch on a dry
/// road and at the wet fade's full 1.
pub const STRETCH_DRY: f32 = 1.2;
pub const STRETCH_WET: f32 = 10.0;
/// `0x78D7B0`: a lamp nearer than this to its own mirror image (`+0x18`
/// less `+0x1C`, twice its height over the ground) takes half the stretch
/// (`0x784260`).
pub const STRETCH_GAP: f32 = 4.0;

/// `0x490920` mode 2's stretch of a reflected corona's up axis: `0x7F39A0`,
/// `1.2 + (10 - 1.2) x fade` with the weather's wet fade (`+0x509C`), whole
/// at a gap of 4 m or more between the lamp and its image (`0x4915D7`: `jp`
/// after `test ah,5`, so an unordered gap takes it whole too) and halved
/// under it (`0x4915B6`). A fade that is not a number reads as dry (ours,
/// the original's never is).
pub fn reflection_stretch(fade: f32, gap: f32) -> f32 {
    let fade = if fade.is_finite() { fade } else { 0.0 };
    let stretch = ((f64::from(STRETCH_WET) - f64::from(STRETCH_DRY)) * f64::from(fade)
        + f64::from(STRETCH_DRY)) as f32;
    if gap < STRETCH_GAP {
        stretch * 0.5
    } else {
        stretch
    }
}

/// `0x490920` mode 2 (`0x491860(view 4, 2)`): a lamp's corona as the road
/// reflection draws it, at its image `mirror` ([`mirrored`]) of the lamp at
/// height `lamp_z`. As mode 1 but for two things: the up axis stretched by
/// [`reflection_stretch`], and the vertex alpha 255 (`0x4915CF`,
/// `0x4915E7`: `fld [0x784544]`) where mode 1 takes `2 x intensity x
/// alpha x fade`, so the reflection is added at its full colour and does
/// not fade with distance before the cut at 200 m (the window `0x78D7A0`,
/// `0x78D7A4` is mode 1's).
#[allow(clippy::too_many_arguments)]
pub fn evaluate_reflected(
    mirror: &Flare,
    layer: &FlareLayer,
    eye: [f32; 3],
    forward: [f32; 3],
    pixel_scale: f32,
    intensity: f32,
    lamp_z: f32,
    wet_fade: f32,
) -> Option<FlareQuad> {
    let stretch = reflection_stretch(wet_fade, lamp_z - mirror.position[2]);
    evaluate_in(
        mirror,
        layer,
        eye,
        forward,
        pixel_scale,
        intensity,
        Some(stretch),
    )
}

/// `0x490920` in mode 1, or mode 2 with its stretch.
fn evaluate_in(
    flare: &Flare,
    layer: &FlareLayer,
    eye: [f32; 3],
    forward: [f32; 3],
    pixel_scale: f32,
    intensity: f32,
    reflection: Option<f32>,
) -> Option<FlareQuad> {
    evaluate_window(
        flare,
        layer,
        eye,
        forward,
        pixel_scale,
        intensity,
        reflection,
        FADE_SQUARED,
    )
}

/// [`evaluate_in`] over a fade window.
#[allow(clippy::too_many_arguments)]
fn evaluate_window(
    flare: &Flare,
    layer: &FlareLayer,
    eye: [f32; 3],
    forward: [f32; 3],
    pixel_scale: f32,
    intensity: f32,
    reflection: Option<f32>,
    window: [f32; 2],
) -> Option<FlareQuad> {
    let to_eye = [
        eye[0] - flare.position[0],
        eye[1] - flare.position[1],
        eye[2] - flare.position[2],
    ];
    let distance_squared = to_eye[0] * to_eye[0] + to_eye[1] * to_eye[1] + to_eye[2] * to_eye[2];
    if distance_squared > window[1] || distance_squared < 1e-6 {
        return None;
    }
    let fade = if distance_squared > window[0] {
        1.0 - (distance_squared - window[0]) / (window[1] - window[0])
    } else {
        1.0
    };
    let distance = distance_squared.sqrt();
    let toward = [
        to_eye[0] / distance,
        to_eye[1] / distance,
        to_eye[2] / distance,
    ];
    let mut intensity = intensity.clamp(0.0, 1.0);
    if flare.flags & 0x5 != 0 {
        let d = &flare.direction;
        let dot = d[0] * toward[0] + d[1] * toward[1] + d[2] * toward[2];
        let facing = if flare.flags & 0x1 != 0 {
            dot.abs()
        } else {
            dot.max(0.0)
        };
        intensity = (intensity * facing.powf(layer.exponent)).min(1.0);
    }
    let depth = -(to_eye[0] * forward[0] + to_eye[1] * forward[1] + to_eye[2] * forward[2]);
    if depth <= 0.0 {
        return None;
    }
    let scale = (depth / pixel_scale.max(1e-3)).clamp(layer.scale[0], layer.scale[1]);
    let half_size = (layer.size[0] + (layer.size[1] - layer.size[0]) * intensity) * scale;
    if !(half_size > 0.0) {
        return None;
    }
    let alpha = match reflection {
        Some(_) => 255.0,
        None => (layer.alpha * intensity * fade * 2.0).min(255.0),
    };
    // Drawn at no alpha in the original; not drawn here.
    if alpha < 0.5 {
        return None;
    }
    Some(FlareQuad {
        center: [
            flare.position[0] + toward[0] * layer.pull,
            flare.position[1] + toward[1] * layer.pull,
            flare.position[2] + toward[2] * layer.pull,
        ],
        half_size,
        stretch: reflection.unwrap_or(1.0),
        color: layer
            .color
            .map(|channel| (channel * intensity).round().clamp(0.0, 255.0) as u8),
        alpha: alpha.round() as u8,
        texture: layer.texture,
    })
}

/// A solid's light markers (`tools/research-run41-42/LIGHTS.md` 2.1): chunk
/// `0x0013401A` inside its `0x80134010`, 80 bytes each, the marker's type at
/// `+0x04` and its position at `+0x40` in the artist's space, relative to the
/// pivot at `+0x70` of the solid's header `0x00134011`, whose payload is
/// aligned to 16. The scenery culler `0x5D6570` spawns a flare of type
/// `10 + type` on each for every instance it draws in the player views
/// (`0x48D8A0`, `0x48AB20`): the cat's eyes' and guardrails' reflectors
/// (10), the post boots' (11), and the traffic lights and median poles
/// (13), which blink.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MarkerSolid {
    pub pivot: [f32; 3],
    /// Each marker's type and position.
    pub markers: Vec<(u32, [f32; 3])>,
}

const SOLID: u32 = 0x8013_4010;
const SOLID_HEADER: u32 = 0x0013_4011;
const SOLID_MARKERS: u32 = 0x0013_401A;
const MARKER_BYTES: usize = 80;

/// Every solid in `bytes` that carries light markers, by the hash a placed
/// instance names it by (its header's `+0x10`), into `out`; the first one
/// seen of a hash is kept.
pub fn parse_marker_solids(bytes: &[u8], out: &mut std::collections::HashMap<u32, MarkerSolid>) {
    let mut current = None::<(u32, [f32; 3])>;
    walk(bytes, 0, bytes.len(), &mut |id, start, end| match id {
        SOLID => current = None,
        SOLID_HEADER => {
            let header = (start + 15) & !15;
            current = (header + 0xC0 <= end)
                .then(|| {
                    let hash = u32_at(bytes, header + 0x10)?;
                    let pivot = [
                        f32_at(bytes, header + 0x70)?,
                        f32_at(bytes, header + 0x74)?,
                        f32_at(bytes, header + 0x78)?,
                    ];
                    Some((hash, pivot))
                })
                .flatten();
        }
        SOLID_MARKERS => {
            let Some((hash, pivot)) = current else {
                return;
            };
            // The records are aligned to 16, behind `0x11111111` filler.
            let mut at = start;
            while at + 4 <= end && u32_at(bytes, at) == Some(0x1111_1111) {
                at += 4;
            }
            let mut markers = Vec::new();
            while at + MARKER_BYTES <= end {
                let (Some(kind), Some(x), Some(y), Some(z)) = (
                    u32_at(bytes, at + 4),
                    f32_at(bytes, at + 0x40),
                    f32_at(bytes, at + 0x44),
                    f32_at(bytes, at + 0x48),
                ) else {
                    break;
                };
                markers.push((kind, [x, y, z]));
                at += MARKER_BYTES;
            }
            if !markers.is_empty() {
                out.entry(hash).or_insert(MarkerSolid { pivot, markers });
            }
        }
        _ => {}
    });
}

/// The flares `0x5D6570` spawns on one placed instance of a marker solid,
/// `rotation`'s rows being where the solid's axes go: each at
/// `(marker - pivot) x instance`, of type `10 + marker type`. A type 3
/// marker's, a traffic light's, points along the level line from the
/// instance's origin out to it and is [`DIRECTIONAL`]; every other one is
/// flagged 2, as the world's lamps are. A type past the table is left out.
pub fn marker_flares(
    solid: &MarkerSolid,
    position: [f32; 3],
    rotation: [[f32; 3]; 3],
) -> Vec<Flare> {
    solid
        .markers
        .iter()
        .filter_map(|&(kind, at)| {
            let kind = kind
                .checked_add(10)
                .and_then(|kind| i8::try_from(kind).ok())
                .filter(|kind| *kind < 15)?;
            let local = std::array::from_fn::<f32, 3, _>(|axis| at[axis] - solid.pivot[axis]);
            let world = std::array::from_fn::<f32, 3, _>(|axis| {
                position[axis]
                    + local[0] * rotation[0][axis]
                    + local[1] * rotation[1][axis]
                    + local[2] * rotation[2][axis]
            });
            if !world.iter().all(|value| value.is_finite()) {
                return None;
            }
            let (direction, flags) = if kind == 13 {
                let out = [world[0] - position[0], world[1] - position[1]];
                let length = (out[0] * out[0] + out[1] * out[1]).sqrt();
                let direction = if length > 1e-4 {
                    [out[0] / length, out[1] / length, 0.0]
                } else {
                    [1.0, 0.0, 0.0]
                };
                (direction, DIRECTIONAL)
            } else {
                ([0.0; 3], 0x2)
            };
            Some(Flare {
                position: world,
                direction,
                kind,
                flags,
            })
        })
        .collect()
}

/// The original's flare pools (`0x82CC30`, sizes at `0x7F3D44`), emptied
/// every frame: 200 for the reflectors, 50 for the blinking lights and type
/// 14, the race intro flag girl's two hand flares (`0x433090`, whose one
/// caller `0x4335C0` places them; `tools/research-sparks/REPORT.md`: no
/// collision spark is a flare).
pub const POOL_SIZES: [usize; 2] = [200, 50];

/// The pool a marker's flare is spawned into; none for a lamp (below 10),
/// which the sections carry and nothing pools.
pub fn pool(kind: i8) -> Option<usize> {
    match kind {
        10..=12 => Some(0),
        13 | 14 => Some(1),
        _ => None,
    }
}

/// `0x803A70`: the cosine to the car's heading a reflector lights from.
pub const REFLECTOR_CONE: f32 = 0.96;

/// A marker flare's intensity this frame, `0x490920`'s gates, or none when
/// it is not drawn. A reflector (10 to 12) lights as the car points at it:
/// `(d - 0.96) / 0.04`, `d` the cosine between the car's heading and the way
/// from the car to it (`0x490E21..0x490E3E`), so only within about 16
/// degrees of where the car points, as a reflector in its headlights would.
/// A blinking light (13) shows while the city's blink is on. Anything else
/// is at 1.
pub fn marker_intensity(
    flare: &Flare,
    car: [f32; 3],
    car_forward: [f32; 3],
    blink_on: bool,
) -> Option<f32> {
    match flare.kind {
        10..=12 => {
            let to = std::array::from_fn::<f32, 3, _>(|axis| flare.position[axis] - car[axis]);
            let length = (to[0] * to[0] + to[1] * to[1] + to[2] * to[2]).sqrt();
            if length < 1e-4 {
                return None;
            }
            let d =
                (to[0] * car_forward[0] + to[1] * car_forward[1] + to[2] * car_forward[2]) / length;
            (d >= REFLECTOR_CONE).then(|| ((d - REFLECTOR_CONE) / (1.0 - REFLECTOR_CONE)).min(1.0))
        }
        13 => blink_on.then_some(1.0),
        _ => Some(1.0),
    }
}

/// The city's blink, `0x82DAF0`, which `0x48AC00` flips every half second
/// of frame time (`0x784260`): on half of every second, one phase for every
/// traffic light in the city.
pub fn blink_on(seconds: f32) -> bool {
    !seconds.is_finite() || (seconds.max(0.0) / 0.5) as u64 % 2 == 0
}

const CONTAINER: u32 = 0x8013_5100;
const HEADER: u32 = 0x0013_5101;
const RECORDS: u32 = 0x0013_5102;
const RECORD_BYTES: usize = 0x30;

/// Every flare in a streamed record's bytes.
pub fn parse_flares(bytes: &[u8]) -> Vec<Flare> {
    let mut out = Vec::new();
    walk(bytes, 0, bytes.len(), &mut |id, start, end| {
        if id == CONTAINER {
            parse_container(&bytes[start..end], &mut out);
        }
    });
    out
}

fn parse_container(bytes: &[u8], out: &mut Vec<Flare>) {
    let mut count = None::<usize>;
    walk(bytes, 0, bytes.len(), &mut |id, start, end| {
        let body = &bytes[start..end];
        match id {
            HEADER => {
                // The header's payload is aligned: find it by its version.
                count = (0..16).step_by(4).find_map(|pad| {
                    (u32_at(body, pad + 8) == Some(3))
                        .then(|| u16_at(body, pad + 0x50))
                        .flatten()
                        .map(usize::from)
                });
            }
            RECORDS => {
                let Some(count) = count else {
                    return;
                };
                let Some(pad) = body
                    .len()
                    .checked_sub(count * RECORD_BYTES)
                    .filter(|pad| *pad < 16)
                else {
                    return;
                };
                for index in 0..count {
                    let record =
                        &body[pad + index * RECORD_BYTES..pad + (index + 1) * RECORD_BYTES];
                    let vector = |from: usize| -> [f32; 3] {
                        std::array::from_fn(|axis| f32_at(record, from + 4 * axis).unwrap_or(0.0))
                    };
                    out.push(Flare {
                        position: vector(0x10),
                        direction: vector(0x20),
                        kind: record[0x2C] as i8,
                        flags: record[0x2D] as i8,
                    });
                }
            }
            _ => {}
        }
    });
}

fn walk(data: &[u8], start: usize, end: usize, visit: &mut dyn FnMut(u32, usize, usize)) {
    let mut at = start;
    while at + 8 <= end {
        let (Some(id), Some(size)) = (u32_at(data, at), u32_at(data, at + 4)) else {
            return;
        };
        let size = size as usize;
        if size > end - at - 8 {
            return;
        }
        visit(id, at + 8, at + 8 + size);
        if id & 0x8000_0000 != 0 && id != CONTAINER {
            walk(data, at + 8, at + 8 + size, visit);
        }
        at += 8 + size;
    }
}

/// `0x7844F4`: a flare closer than this to the ground under it, metres, has
/// no reflection (`0x490920`, kind 2).
pub const MIRROR_NEAR: f32 = 0.05;

/// The road reflection's corona (`0x490920` kind 2, item 57): the flare
/// again under the ground beneath it, `2 g - z`, which is what the flare's
/// `+0x1C` caches, as view 4 sees it through its mirror; `None` within 5 cm
/// of the ground. Its direction turns with it (inferred: the mirrored view
/// sees a directional lamp from below).
pub fn mirrored(flare: &Flare, ground: f32) -> Option<Flare> {
    let z = flare.position[2];
    if !ground.is_finite() || (z - ground).abs() < MIRROR_NEAR {
        return None;
    }
    Some(Flare {
        position: [flare.position[0], flare.position[1], 2.0 * ground - z],
        direction: [flare.direction[0], flare.direction[1], -flare.direction[2]],
        ..*flare
    })
}

/// The ground a flare at height `z` mirrors under: the highest of the
/// surfaces under it at or below it, as a ray down from the lamp meets it
/// (`0x5E72E0`'s query, inferred).
pub fn ground_below(heights: impl IntoIterator<Item = f32>, z: f32) -> Option<f32> {
    heights
        .into_iter()
        .filter(|height| height.is_finite() && *height <= z)
        .fold(None, |best: Option<f32>, height| {
            Some(best.map_or(height, |best| best.max(height)))
        })
}

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    data.get(at..at + 2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    data.get(at..at + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn f32_at(data: &[u8], at: usize) -> Option<f32> {
    u32_at(data, at).map(f32::from_bits)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Item 14 (`tools/research-effects-left/REPORT.md` 1): what a cube
    /// face draws of each kind, and a lamp's mode-1 fade at 62.45 to
    /// 63.25 m on the faces' H of 256.
    #[test]
    fn a_cube_face_draws_its_lamps_and_pool_1() {
        assert_eq!(cube_draw(0), Some(CubeDraw::Lamp));
        assert_eq!(cube_draw(9), Some(CubeDraw::Lamp));
        for kind in 10..=12 {
            assert_eq!(cube_draw(kind), None);
        }
        assert_eq!(cube_draw(13), Some(CubeDraw::Pooled));
        assert_eq!(cube_draw(14), Some(CubeDraw::Pooled));
        let lamp = |x: f32| Flare {
            position: [x, 0.0, 0.0],
            direction: [-1.0, 0.0, 0.0],
            kind: 9,
            flags: 2,
        };
        let layer = layers(9)[0];
        let at = |x: f32| {
            evaluate_cube_lamp(
                &lamp(x),
                &layer,
                [0.0; 3],
                [1.0, 0.0, 0.0],
                CUBE_PIXEL_SCALE,
                1.0,
            )
        };
        let near = at(62.0).expect("inside the window");
        let faded = at(62.85).expect("fading");
        assert!(faded.alpha < near.alpha, "{faded:?} {near:?}");
        assert!(at(63.3).is_none());
        // A directional flare in mode 1 has no facing (`0x487120` unrun).
        let directional = Flare {
            flags: DIRECTIONAL,
            ..lamp(20.0)
        };
        assert!(evaluate_cube_lamp(
            &directional,
            &layer,
            [0.0; 3],
            [1.0, 0.0, 0.0],
            CUBE_PIXEL_SCALE,
            1.0
        )
        .is_none());
    }

    /// Item 57: a lamp 6 m over a road at 14 m mirrors 6 m under it, its
    /// beam turned up; one standing on the road has none; the ground is the
    /// highest surface at or under the lamp, not a deck above it.
    #[test]
    fn a_lamp_is_mirrored_under_its_own_ground() {
        let lamp = Flare {
            position: [10.0, 20.0, 20.0],
            direction: [0.0, 0.6, -0.8],
            kind: 0,
            flags: 0x10,
        };
        let mirror = mirrored(&lamp, 14.0).expect("a reflection");
        assert_eq!(mirror.position, [10.0, 20.0, 8.0]);
        assert_eq!(mirror.direction, [0.0, 0.6, 0.8]);
        assert_eq!((mirror.kind, mirror.flags), (0, 0x10));
        let low = Flare {
            position: [0.0, 0.0, 14.03],
            ..lamp
        };
        assert_eq!(mirrored(&low, 14.0), None);
        assert_eq!(ground_below([13.2, 14.0, 26.5], 20.0), Some(14.0));
        assert_eq!(ground_below([26.5], 20.0), None);
    }

    /// Rain (N7, `0x490920` mode 2): the reflected corona's up axis 1.2 on a
    /// dry road and 10 at the full wet fade, halved for a lamp within 2 m of
    /// its ground (4 m from its image); its alpha 255 where the lamp's own
    /// is faded, its size and place the mode 1 quad's of the image.
    #[test]
    fn a_reflected_corona_stretches_in_the_wet() {
        assert_eq!(reflection_stretch(0.0, 12.0), 1.2);
        assert_eq!(reflection_stretch(1.0, 12.0), 10.0);
        assert_eq!(reflection_stretch(0.5, 12.0), 5.6);
        assert_eq!(reflection_stretch(1.0, 3.9), 5.0);
        assert_eq!(reflection_stretch(1.0, 4.0), 10.0);
        assert_eq!(reflection_stretch(1.0, f32::NAN), 10.0);
        assert_eq!(reflection_stretch(f32::NAN, 12.0), 1.2);
        let h = pixel_scale(50f32.to_radians());
        let high = lamp([0.0, 185.0, 9.0]);
        let image = mirrored(&high, 1.0).expect("an image");
        let eye = [0.0, 0.0, 5.0];
        let main = evaluate(&image, &TYPES[9][0], eye, [0.0, 1.0, 0.0], h).expect("drawn");
        assert!(main.alpha < 220, "faded by distance: {}", main.alpha);
        assert_eq!(main.stretch, 1.0);
        let wet = evaluate_reflected(
            &image,
            &TYPES[9][0],
            eye,
            [0.0, 1.0, 0.0],
            h,
            1.0,
            high.position[2],
            1.0,
        )
        .expect("drawn");
        assert_eq!((wet.alpha, wet.stretch), (255, 10.0));
        assert_eq!((wet.center, wet.half_size), (main.center, main.half_size));
        let low = lamp([0.0, 50.0, 2.5]);
        let image = mirrored(&low, 1.0).expect("an image");
        let dry = evaluate_reflected(
            &image,
            &TYPES[9][0],
            eye,
            [0.0, 1.0, 0.0],
            h,
            1.0,
            low.position[2],
            0.0,
        )
        .expect("drawn");
        assert_eq!(dry.stretch, 0.6);
    }

    fn lamp(at: [f32; 3]) -> Flare {
        Flare {
            position: at,
            direction: [0.0, 0.0, -1.0],
            kind: 9,
            flags: 0x2,
        }
    }

    /// The world lamp's layer: 30 view pixels, warm white, alpha 220 near
    /// by, pulled 4 m towards the eye.
    #[test]
    fn a_near_lamp_is_full_strength() {
        let h = pixel_scale(50f32.to_radians());
        let quad = evaluate(
            &lamp([0.0, 50.0, 5.0]),
            &TYPES[9][0],
            [0.0, 0.0, 5.0],
            [0.0, 1.0, 0.0],
            h,
        )
        .expect("in front and near");
        assert_eq!(quad.color, [110, 100, 75]);
        assert_eq!(quad.alpha, 220);
        assert!((quad.center[1] - 46.0).abs() < 1e-3, "{:?}", quad.center);
        // 50 m deep: 30 pixels at H, so 30 * 50 / H metres.
        assert!((quad.half_size - 30.0 * 50.0 / h).abs() < 1e-3);
        // What the original adds for it: times its alpha, then doubled by
        // the draw, (190, 172, 130).
        assert_eq!(quad.additive_colour(1.0), [95, 86, 65]);
        assert_eq!(quad.additive_colour(0.0), [0, 0, 0]);
    }

    /// Past 179 m the alpha fades, and with it what is added: the fade the
    /// v54 draw threw away with the alpha.
    #[test]
    fn a_far_lamp_adds_less() {
        let h = pixel_scale(50f32.to_radians());
        let near = evaluate(
            &lamp([0.0, 50.0, 5.0]),
            &TYPES[9][0],
            [0.0, 0.0, 5.0],
            [0.0, 1.0, 0.0],
            h,
        )
        .unwrap();
        let far = evaluate(
            &lamp([0.0, 195.0, 5.0]),
            &TYPES[9][0],
            [0.0, 0.0, 5.0],
            [0.0, 1.0, 0.0],
            h,
        )
        .unwrap();
        assert!(far.additive_colour(1.0)[0] < near.additive_colour(1.0)[0] / 2);
    }

    /// Far off the size stops growing at the clamp, and past 179 m it fades
    /// to nothing at 200.
    #[test]
    fn a_far_lamp_clamps_and_fades() {
        let h = pixel_scale(50f32.to_radians());
        let quad = evaluate(
            &lamp([0.0, 190.0, 0.0]),
            &TYPES[9][0],
            [0.0; 3],
            [0.0, 1.0, 0.0],
            h,
        )
        .expect("inside 200 m");
        assert!((quad.half_size - 3.0).abs() < 1e-3, "clamped at 30 * 0.1");
        assert!(quad.alpha < 220 && quad.alpha > 0, "{}", quad.alpha);
        assert!(evaluate(
            &lamp([0.0, 201.0, 0.0]),
            &TYPES[9][0],
            [0.0; 3],
            [0.0, 1.0, 0.0],
            h
        )
        .is_none());
    }

    /// Nothing behind the camera.
    #[test]
    fn a_lamp_behind_is_not_drawn() {
        let h = pixel_scale(1.0);
        assert!(evaluate(
            &lamp([0.0, -20.0, 0.0]),
            &TYPES[9][0],
            [0.0; 3],
            [0.0, 1.0, 0.0],
            h
        )
        .is_none());
    }

    /// A directional flare dims away from where it points.
    #[test]
    fn a_directional_flare_faces_its_way() {
        let h = pixel_scale(1.0);
        let mut flare = lamp([0.0, 20.0, 0.0]);
        flare.flags = 0x4;
        flare.direction = [0.0, -1.0, 0.0];
        let facing = evaluate(&flare, &TYPES[9][0], [0.0; 3], [0.0, 1.0, 0.0], h).unwrap();
        assert_eq!(facing.alpha, 220);
        flare.direction = [1.0, 0.0, 0.0];
        assert!(evaluate(&flare, &TYPES[9][0], [0.0; 3], [0.0, 1.0, 0.0], h).is_none());
    }

    /// The car's lamps light as `0x615630` lights them.
    #[test]
    fn the_car_lamps_follow_the_lights_and_the_brake() {
        let hash = |name: &str| {
            name.bytes().fold(0xFFFF_FFFFu32, |v, b| {
                v.wrapping_mul(33).wrapping_add(u32::from(b))
            })
        };
        assert_eq!(
            car_lamp(hash("LEFT_HEADLIGHT"), true, false),
            Some((0, 1.0))
        );
        assert_eq!(car_lamp(hash("RIGHT_HEADLIGHT"), false, true), None);
        assert_eq!(
            car_lamp(hash("LEFT_BRAKELIGHT"), false, false),
            Some((1, 0.85))
        );
        assert_eq!(
            car_lamp(hash("RIGHT_BRAKELIGHT"), false, true),
            Some((1, 1.0))
        );
        assert_eq!(car_lamp(hash("CENTRE_BRAKELIGHT"), true, false), None);
        assert_eq!(
            car_lamp(hash("CENTRE_BRAKELIGHT"), true, true),
            Some((1, 1.0))
        );
        assert_eq!(car_lamp(hash("CENTRE_HEADLIGHT"), true, true), None);
    }

    /// A tail lamp at 0.85 is smaller and dimmer than under the brake.
    #[test]
    fn a_dimmer_lamp_draws_smaller() {
        let h = pixel_scale(1.0);
        let tail = Flare {
            position: [0.0, 10.0, 0.0],
            direction: [0.0, -1.0, 0.0],
            kind: 1,
            flags: DIRECTIONAL,
        };
        let layer = &TYPES[1][0];
        let dim = evaluate_at(&tail, layer, [0.0; 3], [0.0, 1.0, 0.0], h, 0.85).unwrap();
        let full = evaluate_at(&tail, layer, [0.0; 3], [0.0, 1.0, 0.0], h, 1.0).unwrap();
        assert!(dim.half_size < full.half_size && dim.alpha < full.alpha);
        assert_eq!(full.color, [128, 25, 25]);
    }

    /// A solid with a traffic light's marker, as a record carries it: the
    /// header's payload aligned to 16, the markers behind their filler.
    fn marker_solid_bytes(kind: u32) -> Vec<u8> {
        let chunk = |id: u32, body: &[u8]| {
            let mut out = id.to_le_bytes().to_vec();
            out.extend_from_slice(&(body.len() as u32).to_le_bytes());
            out.extend_from_slice(body);
            out
        };
        // At 8 in the container, so the payload opens at 16.
        let mut header = vec![0u8; 0xC0];
        header[0x10..0x14].copy_from_slice(&0xABCD_0123u32.to_le_bytes());
        for (axis, value) in [1.0f32, 0.0, 2.0].iter().enumerate() {
            header[0x70 + 4 * axis..0x74 + 4 * axis].copy_from_slice(&value.to_le_bytes());
        }
        let mut markers = 0x1111_1111u32.to_le_bytes().repeat(2);
        let mut record = [0u8; MARKER_BYTES];
        record[4..8].copy_from_slice(&kind.to_le_bytes());
        for (axis, value) in [1.22f32, 0.0, 0.73].iter().enumerate() {
            record[0x40 + 4 * axis..0x44 + 4 * axis].copy_from_slice(&value.to_le_bytes());
        }
        markers.extend_from_slice(&record);
        let mut inner = chunk(SOLID_HEADER, &header);
        inner.extend(chunk(SOLID_MARKERS, &markers));
        chunk(SOLID, &inner)
    }

    /// The traffic light: local (0.22, 0, -1.27) off its pivot, turned with
    /// the instance, pointing out along the level line from its origin.
    #[test]
    fn a_traffic_light_marker_makes_a_blinking_flare() {
        let mut solids = std::collections::HashMap::new();
        parse_marker_solids(&marker_solid_bytes(3), &mut solids);
        let solid = solids.get(&0xABCD_0123).expect("the solid, by its hash");
        assert_eq!(solid.pivot, [1.0, 0.0, 2.0]);
        assert_eq!(solid.markers.len(), 1);
        // Turned a quarter: the solid's x is the world's y.
        let rotation = [[0.0, 1.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];
        let flares = marker_flares(solid, [100.0, 50.0, 10.0], rotation);
        assert_eq!(flares.len(), 1);
        let flare = flares[0];
        assert_eq!(flare.kind, 13);
        assert_eq!(flare.flags, DIRECTIONAL);
        assert!(
            (flare.position[0] - 100.0).abs() < 1e-4,
            "{:?}",
            flare.position
        );
        assert!(
            (flare.position[1] - 50.22).abs() < 1e-4,
            "{:?}",
            flare.position
        );
        assert!(
            (flare.position[2] - 8.73).abs() < 1e-4,
            "{:?}",
            flare.position
        );
        assert!(
            (flare.direction[1] - 1.0).abs() < 1e-5,
            "{:?}",
            flare.direction
        );
        assert_eq!(pool(flare.kind), Some(1));
        // A cat's eye is a reflector, flagged as a lamp is.
        let mut solids = std::collections::HashMap::new();
        parse_marker_solids(&marker_solid_bytes(0), &mut solids);
        let flare = marker_flares(&solids[&0xABCD_0123], [0.0; 3], rotation)[0];
        assert_eq!((flare.kind, flare.flags), (10, 0x2));
        assert_eq!(pool(flare.kind), Some(0));
        assert_eq!(pool(9), None);
    }

    /// A reflector lights only as the car points at it, and fully dead ahead.
    #[test]
    fn a_reflector_lights_in_the_cars_heading() {
        let flare = Flare {
            position: [0.0, 50.0, 0.0],
            direction: [0.0; 3],
            kind: 10,
            flags: 0x2,
        };
        let ahead = marker_intensity(&flare, [0.0; 3], [0.0, 1.0, 0.0], false);
        assert!((ahead.unwrap() - 1.0).abs() < 1e-5);
        // 10 degrees off: cos 0.985, a little over half.
        let (sin, cos) = 10f32.to_radians().sin_cos();
        let off = marker_intensity(&flare, [0.0; 3], [sin, cos, 0.0], false).unwrap();
        assert!(off > 0.3 && off < 0.7, "{off}");
        // 20 degrees off is outside the cone.
        let (sin, cos) = 20f32.to_radians().sin_cos();
        assert_eq!(
            marker_intensity(&flare, [0.0; 3], [sin, cos, 0.0], false),
            None
        );
        // Behind the car, nothing.
        assert_eq!(
            marker_intensity(&flare, [0.0; 3], [0.0, -1.0, 0.0], true),
            None
        );
    }

    /// The traffic lights blink together, half of every second.
    #[test]
    fn the_blink_is_half_of_every_second() {
        assert!(blink_on(0.1));
        assert!(!blink_on(0.6));
        assert!(blink_on(1.2));
        let flare = Flare {
            position: [0.0, 50.0, 0.0],
            direction: [0.0, -1.0, 0.0],
            kind: 13,
            flags: DIRECTIONAL,
        };
        assert_eq!(
            marker_intensity(&flare, [0.0; 3], [1.0, 0.0, 0.0], true),
            Some(1.0)
        );
        assert_eq!(
            marker_intensity(&flare, [0.0; 3], [1.0, 0.0, 0.0], false),
            None
        );
        // A lamp out of a section is not gated.
        let lamp = Flare { kind: 9, ..flare };
        assert_eq!(
            marker_intensity(&lamp, [0.0; 3], [1.0, 0.0, 0.0], false),
            Some(1.0)
        );
    }

    /// A container as a section carries it: header and records, each payload
    /// padded to the next 16.
    #[test]
    fn a_container_parses() {
        let mut header = vec![0u8; 4];
        header.extend_from_slice(&[0u8; 0x60]);
        header[4 + 8..4 + 12].copy_from_slice(&3u32.to_le_bytes());
        header[4 + 0x50..4 + 0x52].copy_from_slice(&2u16.to_le_bytes());
        let mut records = vec![0u8; 8];
        for index in 0..2 {
            let mut record = [0u8; RECORD_BYTES];
            record[0x10..0x14].copy_from_slice(&(index as f32 * 10.0).to_le_bytes());
            record[0x2C] = 9;
            record[0x2D] = 2;
            records.extend_from_slice(&record);
        }
        let chunk = |id: u32, body: &[u8]| {
            let mut out = id.to_le_bytes().to_vec();
            out.extend_from_slice(&(body.len() as u32).to_le_bytes());
            out.extend_from_slice(body);
            out
        };
        let mut inner = chunk(HEADER, &header);
        inner.extend(chunk(RECORDS, &records));
        let bytes = chunk(CONTAINER, &inner);
        let flares = parse_flares(&bytes);
        assert_eq!(flares.len(), 2);
        assert_eq!(flares[1].position[0], 10.0);
        assert_eq!(flares[1].kind, 9);
    }
}
