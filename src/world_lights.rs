//! Authored world lighting from `0x80135000` / `0x00135003`.
//!
//! The runtime previously decided what glowed by substring-matching asset
//! names ("SIGN", "NEON", "GLOW", "WINDOW", a catch-all on "LIGHT"), which
//! promoted every billboard, shop sign and building window to an additive,
//! non-depth-writing surface. That is a guess, and it was the source of the
//! reported render artifacts.
//!
//! The game ships the real thing. A census of `STREAML4RA.BUN` found 2,234
//! light records across 249 sections, each carrying a position, packed RGBA
//! colour, radius, direction and an inner/outer falloff pair. Measured value
//! distributions across the whole map:
//!
//!   * colour: `0x969696FF` (2,009), `0x6E6E7DFF` (207), `0x7D6E5FFF` (17),
//!     `0x282837FF` (1);
//!   * outer radius: `30.0` (2,216), `40.0` (17), `10000.0` (1);
//!   * direction: `(0, 0, -1)` on every record.
//!
//! Every authored light points straight down with a 30-unit radius, so this
//! is street and area lighting: the pools cast onto road and ground. It is not
//! sign or window emission, which nothing found so far marks.
//!
//! The single 10,000-radius record sits at `(-4500, -2000, 3000)`, far outside
//! the drivable map, and is treated as the global light rather than a lamp.

/// Container holding a section's light tables.
const CHUNK_LIGHT_CONTAINER: u32 = 0x8013_5000;
/// The light-source table itself.
const CHUNK_LIGHT_RECORDS: u32 = 0x0013_5003;
/// Bytes per light record.
const RECORD_STRIDE: usize = 0x60;
/// Payloads in this family begin with the same `0x1111` alignment prefix used
/// by the texture pools. Striding from the chunk payload start instead shifts
/// every field.
const ALIGNMENT_PREFIX: usize = 8;
/// Beyond this a record is the global/sun light, not a placed lamp.
const GLOBAL_LIGHT_RADIUS: f32 = 1000.0;
/// Guard against a corrupt table consuming the frame budget.
const MAX_LIGHTS_PER_SECTION: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorldLight {
    pub hash: u32,
    pub kind: u32,
    /// Linear 0..1 RGB. Alpha is dropped; every observed record has 0xFF.
    pub colour: [f32; 3],
    pub position: [f32; 3],
    pub direction: [f32; 3],
    /// Full brightness within this distance.
    pub inner_radius: f32,
    /// Zero brightness beyond this distance.
    pub outer_radius: f32,
}

impl WorldLight {
    /// Whether this is the map-wide light rather than a placed lamp.
    pub fn is_global(&self) -> bool {
        self.outer_radius >= GLOBAL_LIGHT_RADIUS
    }

    /// Diffuse contribution at a point with the given surface normal.
    ///
    /// Distance falloff is linear between the inner and outer radius, which
    /// matches the pair the records carry (`10.0` and `30.0`) rather than an
    /// invented inverse-square curve. The direction term is a standard
    /// Lambert cosine against the light's own axis, so a downward lamp lights
    /// upward-facing ground and not the underside of a bridge.
    pub fn contribution(&self, point: [f32; 3], normal: [f32; 3]) -> [f32; 3] {
        let offset = [
            point[0] - self.position[0],
            point[1] - self.position[1],
            point[2] - self.position[2],
        ];
        let distance =
            (offset[0] * offset[0] + offset[1] * offset[1] + offset[2] * offset[2]).sqrt();
        if !distance.is_finite() || distance >= self.outer_radius {
            return [0.0; 3];
        }
        let span = (self.outer_radius - self.inner_radius).max(0.0001);
        let falloff = ((self.outer_radius - distance) / span).clamp(0.0, 1.0);

        // The surface faces the light when its normal opposes the light's
        // direction of travel.
        let facing = -(normal[0] * self.direction[0]
            + normal[1] * self.direction[1]
            + normal[2] * self.direction[2]);
        let lambert = facing.clamp(0.0, 1.0);
        let level = falloff * lambert;
        [
            self.colour[0] * level,
            self.colour[1] * level,
            self.colour[2] * level,
        ]
    }
}

fn u32le(data: &[u8], at: usize) -> Option<u32> {
    data.get(at..at + 4)
        .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
}

fn f32le(data: &[u8], at: usize) -> Option<f32> {
    u32le(data, at).map(f32::from_bits)
}

/// Parses every authored light in a streamed record's payload.
pub fn parse_world_lights(data: &[u8]) -> Vec<WorldLight> {
    let mut lights = Vec::new();
    walk(data, 0, data.len(), 0, &mut lights);
    lights
}

fn walk(data: &[u8], start: usize, len: usize, depth: u32, out: &mut Vec<WorldLight>) {
    if depth > 6 {
        return;
    }
    let end = (start + len).min(data.len());
    let mut at = start;
    while at + 8 <= end {
        let (Some(id), Some(size)) = (u32le(data, at), u32le(data, at + 4)) else {
            return;
        };
        let size = size as usize;
        let payload = at + 8;
        if payload + size > end {
            return;
        }
        match id {
            CHUNK_LIGHT_RECORDS => read_records(data, payload, size, out),
            CHUNK_LIGHT_CONTAINER => walk(data, payload, size, depth + 1, out),
            _ if id & 0x8000_0000 != 0 => walk(data, payload, size, depth + 1, out),
            _ => {}
        }
        at = payload + size;
    }
}

fn read_records(data: &[u8], payload: usize, size: usize, out: &mut Vec<WorldLight>) {
    if size <= ALIGNMENT_PREFIX {
        return;
    }
    let base = payload + ALIGNMENT_PREFIX;
    let count = (size - ALIGNMENT_PREFIX) / RECORD_STRIDE;
    for index in 0..count {
        if out.len() >= MAX_LIGHTS_PER_SECTION {
            return;
        }
        let at = base + index * RECORD_STRIDE;
        let (Some(hash), Some(kind), Some(packed)) = (
            u32le(data, at),
            u32le(data, at + 0x04),
            u32le(data, at + 0x0C),
        ) else {
            return;
        };
        let read3 = |offset: usize| -> Option<[f32; 3]> {
            Some([
                f32le(data, at + offset)?,
                f32le(data, at + offset + 4)?,
                f32le(data, at + offset + 8)?,
            ])
        };
        let (Some(position), Some(direction), Some(outer), Some(inner)) = (
            read3(0x10),
            read3(0x20),
            f32le(data, at + 0x1C),
            f32le(data, at + 0x30),
        ) else {
            return;
        };
        if !position.iter().all(|v| v.is_finite())
            || !direction.iter().all(|v| v.is_finite())
            || !outer.is_finite()
            || !inner.is_finite()
            || outer <= 0.0
        {
            continue;
        }
        let bytes = packed.to_le_bytes();
        out.push(WorldLight {
            hash,
            kind,
            colour: [
                bytes[0] as f32 / 255.0,
                bytes[1] as f32 / 255.0,
                bytes[2] as f32 / 255.0,
            ],
            position,
            direction: normalize(direction),
            inner_radius: inner.clamp(0.0, outer),
            outer_radius: outer,
        });
    }
}

fn normalize(v: [f32; 3]) -> [f32; 3] {
    let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if length <= 0.0001 {
        [0.0, 0.0, -1.0]
    } else {
        [v[0] / length, v[1] / length, v[2] / length]
    }
}

/// Accumulated lighting at a point, clamped to 0..1 per channel.
pub fn accumulate(lights: &[WorldLight], point: [f32; 3], normal: [f32; 3]) -> [f32; 3] {
    let mut total = [0.0f32; 3];
    for light in lights {
        let contribution = light.contribution(point, normal);
        total[0] += contribution[0];
        total[1] += contribution[1];
        total[2] += contribution[2];
    }
    [
        total[0].clamp(0.0, 1.0),
        total[1].clamp(0.0, 1.0),
        total[2].clamp(0.0, 1.0),
    ]
}

/// The fewest faces worth giving a band of its own.
///
/// A fixed band count splits a ten-face scrap of geometry as eagerly as a
/// hundred-face stretch of road, and the scrap gains nothing: its faces were
/// already much the same brightness, and the split buys a draw call. Measured
/// on record 243 under the runtime's own admission gates, 14,264 faces in 525
/// spatial groups, 27.2 faces each:
///
/// | scheme | batches | vs flat | mean channel error |
/// |---|---:|---:|---:|
/// | flat, one tint per chunk | 525 | 1.00x | 20.5 |
/// | fixed 6 bands | 1,061 | 2.02x | 6.9 |
/// | adaptive, floor 8 | 781 | 1.49x | 8.6 |
/// | adaptive, floor 16 | 679 | 1.29x | 10.7 |
/// | adaptive, floor 32 | 600 | 1.14x | 12.8 |
///
/// Eight keeps most of the accuracy of a full split for three quarters of the
/// cost, and it puts the bands where the geometry is big enough to show them.
pub const FACES_PER_BAND: usize = 8;

/// How many bands a group of this many faces may split into, one per
/// `per_band` faces and at most `most`. The cook's `BatchPolicy` supplies
/// both; [`FACES_PER_BAND`] and [`LIGHT_BANDS`] are its defaults.
pub fn bands_for_group_with(faces: usize, per_band: usize, most: u32) -> u32 {
    ((faces / per_band.max(1)) as u32).clamp(1, most.max(1))
}

/// How many levels a batch's brightness is quantised to.
///
/// The world's night is shipped per vertex, but vita2d's textured vertex has
/// no colour channel and the installed SDK carries no shader compiler, so one
/// draw still gets one colour. What buys the resolution back is splitting the
/// draw: the retained batch key carries a brightness band, so a chunk that
/// spans a lamp's pool becomes several batches instead of one averaged one.
///
/// Measured on records 64 and 243, batches against the mean per-channel error
/// away from the true vertex colour:
///
/// | bands | batches (64 / 243) | mean error | worst |
/// |---|---|---|---|
/// | 1 | 550 / 550 | 21.0 / 19.1 | 206 |
/// | 4 | 927 / 889 | 8.7 / 8.2 | 99 |
/// | 6 | 1107 / 1086 | 6.4 / 6.5 | 90 |
/// | 8 | 1312 / 1216 | 4.7 / 5.1 | 72 |
///
/// Six roughly doubles the draw calls, and `world_submit_ms` runs about 3.3
/// microseconds a batch on hardware. This is the first build where the
/// lighting costs frame time, so `draw_runs` and `world_submit_ms` in the log
/// are what say whether six is affordable.
pub const LIGHT_BANDS: u32 = 6;

/// The mean of a face's three vertex colours, as `0x00RRGGBB`.
///
/// The stored word is `0xAARRGGBB`, which is how [`crate::world_semantics`]
/// reads it for emissive hues. The alpha byte is per-object and constant
/// (`0x82` on road, `0xAA` on terrain, `0xFF` on the power lines) rather than
/// per-vertex, so it is not lighting and is dropped.
pub fn face_light(colours: [u32; 3]) -> u32 {
    mean_vertex_light(colours.into_iter())
}

/// The mean of any run of `0xAARRGGBB` or `0x00RRGGBB` colours, as
/// `0x00RRGGBB`. Black when the run is empty.
pub fn mean_vertex_light(colours: impl Iterator<Item = u32>) -> u32 {
    let mut channel = [0u64; 3];
    let mut count = 0u64;
    for colour in colours {
        let bytes = colour.to_be_bytes();
        for (slot, value) in channel.iter_mut().zip(&bytes[1..4]) {
            *slot += u64::from(*value);
        }
        count += 1;
    }
    if count == 0 {
        return 0;
    }
    ((channel[0] / count) as u32) << 16
        | ((channel[1] / count) as u32) << 8
        | (channel[2] / count) as u32
}

/// The brightness band a face falls in.
///
/// Luma rather than each channel separately: the night here is close to two
/// hues, a cold ambient and a warm sodium, and banding all three multiplies
/// the batch count by the cube for about the same error. Measured on record
/// 64, four bands per channel cost 1,297 batches against 927 for four bands of
/// luma, at a worse mean error.
pub fn vertex_light_band(light: u32, bands: u32) -> u32 {
    if bands <= 1 {
        return 0;
    }
    let bytes = light.to_be_bytes();
    let luma =
        f32::from(bytes[1]) * 0.299 + f32::from(bytes[2]) * 0.587 + f32::from(bytes[3]) * 0.114;
    ((luma / 255.0).clamp(0.0, 1.0) * (bands - 1) as f32).round() as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lamp() -> WorldLight {
        // The shape of the dominant record: grey, 30-unit radius, pointing
        // straight down, inner 10.
        WorldLight {
            hash: 0xA69A_C60E,
            kind: 0x0102_0202,
            colour: [0.588, 0.588, 0.588],
            position: [0.0, 0.0, 10.0],
            direction: [0.0, 0.0, -1.0],
            inner_radius: 10.0,
            outer_radius: 30.0,
        }
    }

    fn up() -> [f32; 3] {
        [0.0, 0.0, 1.0]
    }

    #[test]
    fn ground_directly_under_a_lamp_is_lit() {
        let value = lamp().contribution([0.0, 0.0, 0.0], up());
        assert!(value[0] > 0.0, "{value:?}");
    }

    #[test]
    fn brightness_falls_off_with_distance() {
        let light = lamp();
        let near = light.contribution([0.0, 0.0, 0.0], up())[0];
        let far = light.contribution([0.0, 0.0, -20.0], up())[0];
        assert!(near > far, "near {near} should exceed far {far}");
    }

    #[test]
    fn nothing_is_lit_beyond_the_outer_radius() {
        assert_eq!(lamp().contribution([0.0, 0.0, -25.0], up()), [0.0; 3]);
        assert_eq!(lamp().contribution([100.0, 0.0, 10.0], up()), [0.0; 3]);
    }

    #[test]
    fn a_downward_lamp_does_not_light_a_downward_face() {
        // The underside of a bridge must stay dark under a street light.
        let value = lamp().contribution([0.0, 0.0, 0.0], [0.0, 0.0, -1.0]);
        assert_eq!(value, [0.0; 3]);
    }

    #[test]
    fn a_vertical_wall_gets_no_light_from_a_vertical_lamp() {
        let value = lamp().contribution([0.0, 0.0, 0.0], [1.0, 0.0, 0.0]);
        assert!(value[0].abs() < 1e-6, "{value:?}");
    }

    #[test]
    fn the_global_light_is_identified_by_its_radius() {
        let mut light = lamp();
        assert!(!light.is_global());
        light.outer_radius = 10_000.0;
        assert!(light.is_global());
    }

    #[test]
    fn accumulation_saturates_rather_than_overflowing() {
        let lights = vec![lamp(); 40];
        let value = accumulate(&lights, [0.0, 0.0, 0.0], up());
        assert!(value.iter().all(|c| (0.0..=1.0).contains(c)), "{value:?}");
        assert!(value[0] > 0.9);
    }

    #[test]
    fn a_record_round_trips_through_the_parser() {
        // 0x80135000 { 0x00135003 { 0x1111 prefix, one record } }
        let mut record = vec![0u8; RECORD_STRIDE];
        record[0x00..0x04].copy_from_slice(&0xA69A_C60Eu32.to_le_bytes());
        record[0x04..0x08].copy_from_slice(&0x0102_0202u32.to_le_bytes());
        // Measured 0x969696FF: bytes 96 96 96 FF.
        record[0x0C..0x10].copy_from_slice(&[0x96, 0x96, 0x96, 0xFF]);
        for (i, v) in [-2767.2f32, 2467.8, 282.6].iter().enumerate() {
            record[0x10 + i * 4..0x14 + i * 4].copy_from_slice(&v.to_le_bytes());
        }
        record[0x1C..0x20].copy_from_slice(&30.0f32.to_le_bytes());
        for (i, v) in [0.0f32, 0.0, -1.0].iter().enumerate() {
            record[0x20 + i * 4..0x24 + i * 4].copy_from_slice(&v.to_le_bytes());
        }
        record[0x30..0x34].copy_from_slice(&10.0f32.to_le_bytes());

        let mut inner = vec![0x11u8; ALIGNMENT_PREFIX];
        inner.extend_from_slice(&record);

        let mut records_chunk = CHUNK_LIGHT_RECORDS.to_le_bytes().to_vec();
        records_chunk.extend_from_slice(&(inner.len() as u32).to_le_bytes());
        records_chunk.extend_from_slice(&inner);

        let mut container = CHUNK_LIGHT_CONTAINER.to_le_bytes().to_vec();
        container.extend_from_slice(&(records_chunk.len() as u32).to_le_bytes());
        container.extend_from_slice(&records_chunk);

        let lights = parse_world_lights(&container);
        assert_eq!(lights.len(), 1);
        let light = lights[0];
        assert_eq!(light.hash, 0xA69A_C60E);
        assert_eq!(light.kind, 0x0102_0202);
        assert!((light.colour[0] - 0.588).abs() < 0.01);
        assert!((light.position[0] + 2767.2).abs() < 0.1);
        assert_eq!(light.direction, [0.0, 0.0, -1.0]);
        assert_eq!(light.outer_radius, 30.0);
        assert_eq!(light.inner_radius, 10.0);
    }

    #[test]
    fn skipping_the_alignment_prefix_matters() {
        // Reading from the chunk payload start instead would take the 0x1111
        // filler as the first record's hash.
        let mut inner = vec![0x11u8; ALIGNMENT_PREFIX];
        inner.extend_from_slice(&vec![0u8; RECORD_STRIDE]);
        let mut chunk = CHUNK_LIGHT_RECORDS.to_le_bytes().to_vec();
        chunk.extend_from_slice(&(inner.len() as u32).to_le_bytes());
        chunk.extend_from_slice(&inner);
        // An all-zero record has outer_radius 0 and is rejected, so a correct
        // parse yields nothing rather than a bogus light at 0x11111111.
        assert!(parse_world_lights(&chunk).is_empty());
    }

    #[test]
    fn truncated_and_empty_payloads_do_not_panic() {
        assert!(parse_world_lights(&[]).is_empty());
        assert!(parse_world_lights(&[0u8; 7]).is_empty());
        let mut chunk = CHUNK_LIGHT_RECORDS.to_le_bytes().to_vec();
        chunk.extend_from_slice(&4u32.to_le_bytes());
        chunk.extend_from_slice(&[0x11, 0x11, 0x11, 0x11]);
        assert!(parse_world_lights(&chunk).is_empty());
    }
}

#[cfg(test)]
mod vertex_light_tests {
    use super::*;

    /// The two ends of the road beside the lamp post run
    /// 0025 stopped at, straight out of `TRN_UC_RoadA_CHOP_C12_R2` in record 63: the
    /// vertex under the lamp and one thirty metres along.
    const UNDER_THE_LAMP: u32 = 0x82CB_A875;
    const DOWN_THE_ROAD: u32 = 0x8207_080B;

    #[test]
    fn the_alpha_byte_is_not_part_of_the_colour() {
        // 0x82 is the road's per-object constant, not a per-vertex level, and
        // letting it into the mean would wash every road surface the same.
        assert_eq!(face_light([0x8200_0000; 3]), 0x0000_0000);
        assert_eq!(face_light([0xFF00_0000; 3]), 0x0000_0000);
    }

    #[test]
    fn a_face_takes_the_mean_of_its_three_corners() {
        assert_eq!(
            face_light([0x00FF_0000, 0x0000_0000, 0x0000_0000]),
            0x0055_0000
        );
        assert_eq!(face_light([UNDER_THE_LAMP; 3]), 0x00CB_A875);
    }

    /// The whole point. The lamp pool and the dark road thirty metres away
    /// must not land in the same band, or they draw in the same call with the
    /// same colour, which is what made lamp posts light nothing.
    #[test]
    fn the_lamp_pool_and_the_dark_road_are_different_bands() {
        let lit = vertex_light_band(face_light([UNDER_THE_LAMP; 3]), LIGHT_BANDS);
        let dark = vertex_light_band(face_light([DOWN_THE_ROAD; 3]), LIGHT_BANDS);
        assert!(
            lit > dark + 1,
            "the pool banded to {lit} and the dark road to {dark}, which is not a pool"
        );
    }

    #[test]
    fn a_band_is_never_out_of_range() {
        for value in 0..=255u32 {
            let grey = value << 16 | value << 8 | value;
            assert!(vertex_light_band(grey, LIGHT_BANDS) < LIGHT_BANDS);
        }
        assert!(vertex_light_band(0xFFFF_FFFF, LIGHT_BANDS) < LIGHT_BANDS);
    }

    #[test]
    fn banding_is_monotonic_in_brightness() {
        let mut previous = 0;
        for value in 0..=255u32 {
            let band = vertex_light_band(value << 16 | value << 8 | value, LIGHT_BANDS);
            assert!(band >= previous, "band fell from {previous} to {band}");
            previous = band;
        }
        assert_eq!(previous, LIGHT_BANDS - 1, "the top band is never reached");
    }

    #[test]
    fn an_empty_run_is_black_rather_than_a_divide_by_zero() {
        assert_eq!(mean_vertex_light(std::iter::empty()), 0);
    }
}

#[cfg(test)]
mod adaptive_band_tests {
    use super::*;

    fn bands_for_group(faces: usize) -> u32 {
        bands_for_group_with(faces, FACES_PER_BAND, LIGHT_BANDS)
    }

    /// Run 0027 is what this exists to prevent: 15,506 batches against run
    /// 0026's 3,417, and 12.4 fps against 58.6. Most of that was the panorama,
    /// but a fixed band count contributed its own share by splitting geometry
    /// too small to be worth a draw call.
    #[test]
    fn a_small_group_is_never_split() {
        for faces in 0..FACES_PER_BAND * 2 {
            assert_eq!(
                bands_for_group(faces),
                1,
                "{faces} faces is not enough geometry to be worth two draw calls"
            );
        }
    }

    #[test]
    fn a_large_group_gets_the_full_range_and_no_more() {
        assert_eq!(
            bands_for_group(FACES_PER_BAND * LIGHT_BANDS as usize),
            LIGHT_BANDS
        );
        assert_eq!(bands_for_group(100_000), LIGHT_BANDS);
    }

    #[test]
    fn the_band_count_never_falls_as_a_group_grows() {
        let mut previous = 1;
        for faces in 0..1024 {
            let bands = bands_for_group(faces);
            assert!(bands >= previous);
            previous = bands;
        }
    }

    /// A group allowed only one band must put everything in it, whatever the
    /// colours are, or the key would split anyway and the floor would buy
    /// nothing.
    #[test]
    fn one_band_swallows_every_colour() {
        for value in 0..=255u32 {
            assert_eq!(vertex_light_band(value << 16 | value << 8 | value, 1), 0);
        }
    }

    /// Whatever the band count, the pool and the dark road must still part.
    #[test]
    fn two_bands_are_enough_to_part_the_pool_from_the_road() {
        let lamp = face_light([0x82CB_A875; 3]);
        let road = face_light([0x8207_080B; 3]);
        for bands in 2..=LIGHT_BANDS {
            assert!(
                vertex_light_band(lamp, bands) > vertex_light_band(road, bands),
                "at {bands} bands the lamp pool and the dark road collapsed together"
            );
        }
    }
}
