//! The minimap (item 53): the original's map of Bayview in the HUD's bottom
//! left, as `0x4CA840` shows it.
//!
//! **The map** is `TRACKS/TRACKMAP4000.BIN`, one 512 by 512 DXT3 texture of
//! the whole city whose alpha is zero in every block, so it is drawn opaque.
//! **The calibration** is track 4000's record in `GLOBALB.BUN`'s `0x34201`
//! run (`0x5D3EB0` loads it, `0x5D3E40` finds it by the short at `+0x8A`):
//! the texture's left edge at `+0xAC`, its top at `+0xB0`, its width in
//! metres at `+0xB4` and a zoom at `+0xC0`, with `u = (x - left) / width`
//! and `v = (top - y) / width`. **The window** the HUD shows is `0.3 / zoom`
//! of the texture's width across (`0x78758C`), 1,127 m of Bayview, and it
//! turns with the car's heading when the minimap option is 2 (`0x83AA1C`).
//!
//! **The layout** is `HUD_SingleRace.fng`: the map and its mask 128 by 128
//! at (-223, 142) of a 640 by 480 screen centred on the origin. Scaled to
//! the Vita's 544 lines and pinned to the left edge, that is a disc 145
//! pixels across centred at (110, 433). The ring round it is
//! `MINIMAP_BORDER`, a quarter drawn four times; `MINIMAP_NORTH_INDICATOR`
//! rides the ring at north and `MINIMAP_ICON_CAR` marks the car, all in
//! `InGameCommon.bun`.
//!
//! **The order**, first to last, by the package's depths: the ring (100),
//! the filter's note (99 to 76, `feng::map_filter_note`), the map (9), the icons (8), the player's arrow (2), the north marker and
//! the GPS's target (1). The icons are drawn each at its own object's place
//! (`<KIND>INDICATOR_<n>`, [`IconOrder`]): the racers, the showcases, then
//! the races and the shops as the package holds them.
//!
//! Drawn here as a fan over the disc with the calibration's UVs turned by
//! the heading, which needs neither the mask texture nor a stencil.

/// The free-roam track's number. A track's map is `TRACKS/TRACKMAP<n>.BIN`,
/// its texture named the same (`bStringHash("TRACKMAP4000")`, `F7600936`);
/// a test run shows its own track's (item 80).
pub const FREE_ROAM_TRACK: i16 = 4000;

/// `0x78758C`: the window's width as a share of the texture's, over zoom.
pub const WINDOW_SHARE: f32 = 0.3;

/// The disc on the Vita's screen: the FNG's 128-pixel map at (-223, 142)
/// of a centred 640 by 480, scaled by 544 / 480 and held to the left edge.
pub const CENTRE: [f32; 2] = [110.0, 433.0];
pub const RADIUS: f32 = 72.5;

/// A unit of the package's canvas on the disc, pixels.
pub const UNIT: f32 = RADIUS / 64.0;

/// Segments of the fan round the disc.
pub const SEGMENTS: usize = 40;

const CHUNK_TRACK_INFO: u32 = 0x0003_4201;
const RECORD_BYTES: usize = 0x128;

/// Where the map texture lies on the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Calibration {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub zoom: f32,
}

fn le_u32(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn le_f32(bytes: &[u8], at: usize) -> Option<f32> {
    Some(f32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

/// Track `track`'s calibration out of `GLOBALB.BUN`'s top-level chunks.
pub fn find_calibration(globalb: &[u8], track: i16) -> Option<Calibration> {
    let mut at = 0usize;
    while at + 8 <= globalb.len() {
        let id = le_u32(globalb, at)?;
        let size = le_u32(globalb, at + 4)? as usize;
        let payload = at + 8;
        let next = payload.checked_add(size)?;
        if next > globalb.len() {
            return None;
        }
        if id == CHUNK_TRACK_INFO {
            for record in (payload..next.saturating_sub(RECORD_BYTES - 1)).step_by(RECORD_BYTES) {
                let number =
                    i16::from_le_bytes(globalb.get(record + 0x8A..record + 0x8C)?.try_into().ok()?);
                if number == track {
                    let calibration = Calibration {
                        left: le_f32(globalb, record + 0xAC)?,
                        top: le_f32(globalb, record + 0xB0)?,
                        width: le_f32(globalb, record + 0xB4)?,
                        zoom: le_f32(globalb, record + 0xC0)?,
                    };
                    return (calibration.width > 0.0 && calibration.zoom > 0.0)
                        .then_some(calibration);
                }
            }
            return None;
        }
        at = next;
    }
    None
}

impl Calibration {
    /// A world point on the map texture.
    pub fn uv(&self, x: f32, y: f32) -> [f32; 2] {
        [(x - self.left) / self.width, (self.top - y) / self.width]
    }

    /// The window's width in metres.
    pub fn window_metres(&self) -> f32 {
        WINDOW_SHARE / self.zoom * self.width
    }

    /// Metres of world per pixel of the disc.
    pub fn metres_per_pixel(&self) -> f32 {
        self.window_metres() / (2.0 * RADIUS)
    }
}

/// What the disc shows: the calibration, where the car is and which way
/// the map is turned.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub calibration: Calibration,
    /// The car, in world metres.
    pub centre: [f32; 2],
    /// The world direction that points up the screen, radians from +x:
    /// the car's heading when the map turns with it, north (pi / 2) when
    /// not.
    pub up: f32,
}

impl View {
    /// The world point under a pixel `offset` from the disc's centre,
    /// screen x right and y down.
    pub fn world_at(&self, offset: [f32; 2]) -> [f32; 2] {
        let scale = self.calibration.metres_per_pixel();
        let (sin, cos) = self.up.sin_cos();
        // Up the screen is `(cos, sin)` on the world; right is a quarter
        // turn clockwise of it.
        let forward = [cos, sin];
        let right = [sin, -cos];
        let across = offset[0] * scale;
        let upward = -offset[1] * scale;
        [
            self.centre[0] + right[0] * across + forward[0] * upward,
            self.centre[1] + right[1] * across + forward[1] * upward,
        ]
    }

    /// The pixel offset from the disc's centre of a world point.
    pub fn screen_of(&self, world: [f32; 2]) -> [f32; 2] {
        let scale = self.calibration.metres_per_pixel();
        let (sin, cos) = self.up.sin_cos();
        let dx = world[0] - self.centre[0];
        let dy = world[1] - self.centre[1];
        let upward = (dx * cos + dy * sin) / scale;
        let across = (dx * sin - dy * cos) / scale;
        [across, -upward]
    }

    /// The fan: `SEGMENTS` triangles of `(screen x, screen y, u, v)`, three
    /// corners each, the centre first.
    pub fn fan(&self) -> Vec<[f32; 4]> {
        let vertex = |offset: [f32; 2]| {
            let [x, y] = self.world_at(offset);
            let [u, v] = self.calibration.uv(x, y);
            // Off the texture's edge the map would wrap round; hold it at
            // the edge instead.
            [
                CENTRE[0] + offset[0],
                CENTRE[1] + offset[1],
                u.clamp(0.0, 1.0),
                v.clamp(0.0, 1.0),
            ]
        };
        let rim = |index: usize| {
            let angle = index as f32 / SEGMENTS as f32 * std::f32::consts::TAU;
            vertex([RADIUS * angle.cos(), RADIUS * angle.sin()])
        };
        let centre = vertex([0.0, 0.0]);
        (0..SEGMENTS)
            .flat_map(|index| [centre, rim(index), rim(index + 1)])
            .collect()
    }

    /// Where north points on the screen, radians clockwise from up.
    pub fn north_on_screen(&self) -> f32 {
        self.up - std::f32::consts::FRAC_PI_2
    }

    /// Where a heading points on the screen, radians clockwise from up.
    pub fn heading_on_screen(&self, heading: f32) -> f32 {
        self.up - heading
    }
}

/// The map texture made opaque. Its DXT3 blocks carry alpha 0 throughout,
/// which the original's draw ignores; here every block's explicit alpha is
/// set to 15 and the RGBA copy's to 255, so it uploads compressed and draws
/// as the picture it is.
pub fn make_opaque(texture: &mut crate::world_texture_decode::DecodedWorldTexture) {
    if let Some(compressed) = texture.compressed.as_mut() {
        if compressed.format == crate::world_tpk::WorldTexFormat::Dxt3 {
            for block in compressed.payload.chunks_exact_mut(16) {
                block[..8].fill(0xFF);
            }
        }
    }
    for pixel in texture.rgba.chunks_exact_mut(4) {
        pixel[3] = 0xFF;
    }
}

/// A quad's four corners, `(x, y, u, v)`, as two triangles: `half` pixels
/// either side of `centre`, turned `angle` radians clockwise, the texture
/// upright at no turn.
pub fn turned_quad(centre: [f32; 2], half: [f32; 2], angle: f32) -> [[f32; 4]; 6] {
    let (sin, cos) = angle.sin_cos();
    let corner = |x: f32, y: f32, u: f32, v: f32| {
        [
            centre[0] + x * cos - y * sin,
            centre[1] + x * sin + y * cos,
            u,
            v,
        ]
    };
    let a = corner(-half[0], -half[1], 0.0, 0.0);
    let b = corner(half[0], -half[1], 1.0, 0.0);
    let c = corner(half[0], half[1], 1.0, 1.0);
    let d = corner(-half[0], half[1], 0.0, 1.0);
    [a, b, c, a, c, d]
}

/// An icon's size on the disc: 14.5 of the package's 128-unit disc (FENG.md
/// 4.5), in pixels.
pub const ICON_SIZE: f32 = 14.5 * RADIUS / 64.0;

/// How far from the centre an icon is pinned when its place is off the disc:
/// 0.55 of the window across (`0x4CA840`, `0x78E08C`), just outside the rim.
pub const ICON_PIN_SHARE: f32 = 0.55;

/// How far an icon's place may be, in windows across, for it to be drawn at
/// all (`0x4CA840`): 1, about 1.1 km in Bayview, in any race, an outrun
/// with them, and in free roam; there 10, the whole city, while the GPS
/// runs, at the career's stage 0 and while a magazine's task is held.
pub fn icon_reach(racing: bool, guided: bool, stage_zero: bool, task: bool) -> f32 {
    if !racing && (guided || stage_zero || task) {
        10.0
    } else {
        1.0
    }
}

/// The safe-house icon's tint for a shop of the original's type
/// (`<KIND>INDICATOR_%d`, the package's colours through `0x7F6828`): the
/// garage purple, the Graphics shop red, the Body shop green, Car
/// Specialties olive, the performance shop blue, the car lot teal. `None`
/// for a type the table has no pool for.
pub fn shop_tint(kind: crate::shops::ShopKind) -> Option<[u8; 3]> {
    use crate::shops::ShopKind;
    Some(match kind {
        ShopKind::Garage => [91, 2, 125],
        ShopKind::Graphics => [114, 16, 29],
        ShopKind::Body => [16, 112, 16],
        ShopKind::Specialties => [128, 128, 0],
        ShopKind::Performance => [43, 100, 164],
        ShopKind::CarLot => [82, 163, 163],
        ShopKind::Uniques => return None,
    })
}

/// A career key's indicator (`<KIND>INDICATOR_%d` of `0x7F6828`, the
/// colours `HUD_SingleRace.fng`'s, `tools/research-open/OPEN.md` O5b): a race
/// the flag in its type's colour, a sponsor's race the cross in it
/// (`0x4AC460`), a special event the cop star. The art's index in
/// `main.rs`'s `minimap_art`: 4 the flag, 5 the cross, 6 the star. `None`
/// for a feature with no career icon.
pub fn career_icon(feature: u8, sponsor: bool) -> Option<([u8; 3], usize)> {
    let colour = match feature {
        12 => [165, 60, 233],
        13 => [50, 130, 200],
        14 => [130, 190, 230],
        15 => [202, 244, 138],
        16 => [14, 156, 14],
        17 => [190, 180, 45],
        18 => [207, 128, 48],
        5 => return Some(([190, 180, 45], 6)),
        _ => return None,
    };
    Some((colour, if sponsor { 5 } else { 4 }))
}

/// The disc's icon for a feature of `0x7F6828`: [`career_icon`]'s, a
/// shop's safe house in [`shop_tint`]'s colour, and the star in `Static`'s
/// (`0x4AC620` runs the key's script, which the HUD packages' showcases
/// alone have; the World Map's stays as it rests).
pub fn disc_icon(feature: u8, sponsor: bool) -> Option<([u8; 3], usize)> {
    use crate::shops::ShopKind;
    let shop = match feature {
        5 => return Some(([210, 195, 25], 6)),
        6 => ShopKind::Garage,
        7 => ShopKind::Graphics,
        8 => ShopKind::Body,
        9 => ShopKind::Specialties,
        10 => ShopKind::Performance,
        11 => ShopKind::CarLot,
        _ => return career_icon(feature, sponsor),
    };
    Some((shop_tint(shop)?, 3))
}

/// `0x7F6828`'s names by feature, `<name>INDICATOR_<n>` in a package. The
/// start line (1) and the player's car (4) are not among the icons.
const INDICATORS: [&str; FEATURES] = [
    "",
    "",
    "",
    "AIRACER",
    "",
    "SHOWCASE",
    "CRIB",
    "PAINTSHOP",
    "PARTSSHOP",
    "ICESHOP",
    "PERFORMANCESHOP",
    "CARLOT",
    "CIRCUITEVENT",
    "DRAGEVENT",
    "STREETEVENT",
    "DRIFTEVENT",
    "SPRINTEVENT",
    "URLEVENT",
    "SUVEVENT",
];
const FEATURES: usize = 19;
/// The most indicators a kind has: the World Map's 0 to 9.
const POOL: usize = 10;
const NO_OBJECT: u8 = u8::MAX;

/// The racers' feature.
pub const RACER: u8 = 3;
/// The HUD's indexes of a kind, 0 to 7 (`0x4DB900`).
pub const HUD_POOL: usize = 8;
/// The World Map's, asked for by name with no bound (`0x4B0670`).
pub const MAP_POOL: usize = POOL;

/// Where each of a package's `<KIND>INDICATOR_<n>` stands in its drawing
/// order: its rank among them, the lowest drawn first. Read once as the
/// package loads; an icon whose kind has run out of indicators has no rank
/// and is not drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct IconOrder([[u8; POOL]; FEATURES]);

impl IconOrder {
    pub fn read(package: &crate::feng::Package, pool: usize) -> Self {
        let mut ranks = [[NO_OBJECT; POOL]; FEATURES];
        let names: Vec<(u32, usize, usize)> = INDICATORS
            .iter()
            .enumerate()
            .filter(|(_, name)| !name.is_empty())
            .flat_map(|(feature, name)| {
                (0..pool.min(POOL)).map(move |index| {
                    let name = format!("{name}INDICATOR_{index}");
                    (crate::feng::feng_hash(&name), feature, index)
                })
            })
            .collect();
        let mut rank = 0;
        for object in package.drawing_order() {
            let hash = package.objects[object].hash;
            for &(_, feature, index) in names.iter().filter(|name| name.0 == hash) {
                ranks[feature][index] = rank;
                rank += 1;
            }
        }
        IconOrder(ranks)
    }

    pub fn rank(&self, feature: u8, index: usize) -> Option<u8> {
        let rank = *self.0.get(usize::from(feature))?.get(index)?;
        (rank != NO_OBJECT).then_some(rank)
    }

    /// The racers' indexes in the order they are drawn, past the ranks'
    /// end [`usize::MAX`].
    pub fn racers(&self) -> [usize; POOL] {
        let mut order: [usize; POOL] = std::array::from_fn(|index| index);
        let rank = |index: usize| self.0[usize::from(RACER)][index];
        order.sort_unstable_by_key(|&index| rank(index));
        order.map(|index| {
            if rank(index) == NO_OBJECT {
                usize::MAX
            } else {
                index
            }
        })
    }
}

/// The World Map's car among its package's objects.
pub const MAP_CAR: u32 = 0xDD9E_F5FF;

/// Whether each of the World Map's package's objects is drawn over the car
/// and so over every icon, by its index: the picked place's rings and the
/// legend.
pub fn over_the_car(package: &crate::feng::Package) -> Vec<bool> {
    let mut over = vec![false; package.objects.len()];
    let mut past = false;
    for object in package.drawing_order() {
        over[object] = past;
        past |= package.objects[object].hash == MAP_CAR;
    }
    over
}

/// Which indicator of its kind each icon gets, in the order they are made:
/// the kinds' counters (`0x4DB900`'s lists, first come first served;
/// `0x4E0440`'s counters, from 1).
#[derive(Clone, Copy, Debug)]
pub struct Taken([usize; FEATURES]);

impl Taken {
    pub fn from(first: usize) -> Self {
        Taken([first; FEATURES])
    }

    pub fn next(&mut self, feature: u8) -> usize {
        match self.0.get_mut(usize::from(feature)) {
            Some(count) => {
                *count += 1;
                *count - 1
            }
            None => usize::MAX,
        }
    }
}

/// A career key as an icon on the disc.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Icon {
    pub place: [f32; 2],
    pub zone_hash: u32,
    /// Its key's type (`career::key_type`), the World Map's filter's.
    pub key_type: u8,
    /// Its art in `main.rs`'s `minimap_art`, and its tint.
    pub art: usize,
    pub tint: [u8; 3],
    pub rank: u8,
}

/// A career key as the disc's icons are made from it.
#[derive(Clone, Copy, Debug)]
pub struct Key {
    /// `career::key_type`.
    pub key_type: u8,
    pub feature: u8,
    pub sponsor: bool,
    pub event: bool,
    /// Its owner shows on the maps (`career::key_visible`).
    pub shown: bool,
    pub zone_hash: u32,
    pub place: [f32; 2],
}

/// The disc's icons in the order they are drawn, from the career's keys in
/// theirs (`0x4EC950`): every key takes the next indicator of its kind but
/// a race's that does not show (`0x4EC8C0`); a shop's that does not show
/// holds its own hidden. Without a package's order (`None`) each is drawn
/// as it comes. Made when the career's view is, not a frame.
pub fn icons(order: Option<&IconOrder>, keys: impl Iterator<Item = Key>) -> Vec<Icon> {
    let mut taken = Taken::from(0);
    let mut icons: Vec<Icon> = keys
        .filter(|key| key.shown || !key.event)
        .filter_map(|key| {
            let index = taken.next(key.feature);
            if !key.shown {
                return None;
            }
            let rank = match order {
                Some(order) => order.rank(key.feature, index)?,
                None => 0,
            };
            let (tint, art) = disc_icon(key.feature, key.sponsor)?;
            Some(Icon {
                place: key.place,
                zone_hash: key.zone_hash,
                key_type: key.key_type,
                art,
                tint,
                rank,
            })
        })
        .collect();
    icons.sort_by_key(|icon| icon.rank);
    icons
}

impl View {
    /// Where an icon for a world point goes on the screen (`0x4CA840`): its
    /// place on the disc, or pinned at [`ICON_PIN_SHARE`] of the window
    /// along its bearing when it is farther out; `None` past `reach`
    /// windows ([`icon_reach`]).
    pub fn icon_at(&self, world: [f32; 2], reach: f32) -> Option<[f32; 2]> {
        let [x, y] = self.screen_of(world);
        let window = 2.0 * RADIUS;
        let away = (x * x + y * y).sqrt() / window;
        if away > reach {
            return None;
        }
        let scale = if away > ICON_PIN_SHARE {
            ICON_PIN_SHARE / away
        } else {
            1.0
        };
        Some([CENTRE[0] + x * scale, CENTRE[1] + y * scale])
    }

    /// The north marker, 32 by 16 units riding the ring 72 out, turned with
    /// it.
    pub fn north(&self) -> [[f32; 4]; 6] {
        let angle = self.north_on_screen();
        turned_quad(
            [
                CENTRE[0] + 72.0 * UNIT * angle.sin(),
                CENTRE[1] - 72.0 * UNIT * angle.cos(),
            ],
            [16.0 * UNIT, 8.0 * UNIT],
            angle,
        )
    }
}

/// The north marker's colour.
pub const NORTH_TINT: [u8; 4] = [207, 128, 48, 200];

/// The two rings of the GPS's target on the disc and of the search under
/// it, the later drawn first; `Init` goes on to their loop, `PULSE`.
pub const TARGET_RINGS: [u32; 2] = [0x4F64_9314, 0x4F64_9313];
/// The target's own (`0x697D2BCA`) are drawn in this blue.
pub const TARGET_TINT: [u8; 3] = [0, 128, 255];
/// `PULSE`'s length, ms.
pub const TARGET_PULSE: f32 = 1600.0;
/// Each ring's keys in the pulse, ms: its size, units, and its alpha.
const RING_SIZES: [[[f32; 2]; 4]; 2] = [
    [[0.0, 28.75], [400.0, 28.75], [1000.0, 56.0], [1600.0, 70.0]],
    [[0.0, 28.75], [200.0, 37.833], [600.0, 56.0], [1200.0, 70.0]],
];
const RING_ALPHAS: [[[f32; 2]; 4]; 2] = [
    [[0.0, 0.0], [400.0, 255.0], [1000.0, 180.0], [1600.0, 0.0]],
    [[0.0, 0.0], [200.0, 255.0], [600.0, 180.0], [1200.0, 0.0]],
];
/// The scale the target's group rests at, its `Init` gone on to
/// `0x036FB281`.
const TARGET_SCALE: f32 = 0.8;

/// One of [`TARGET_RINGS`] at `t` ms of the pulse: its half size in pixels
/// and its alpha.
pub fn target_ring(ring: usize, t: f32) -> (f32, u8) {
    let t = t.rem_euclid(TARGET_PULSE);
    let at = |keys: &[[f32; 2]; 4]| {
        let next = keys.iter().position(|key| key[0] > t);
        next.map_or(keys[3][1], |next| {
            let ([t0, a], [t1, b]) = (keys[next - 1], keys[next]);
            a + (b - a) * (t - t0) / (t1 - t0)
        })
    };
    (
        at(&RING_SIZES[ring]) * TARGET_SCALE * 0.5 * UNIT,
        at(&RING_ALPHAS[ring]) as u8,
    )
}

/// The player's arrow's colour, every HUD package's.
pub const PLAYER_TINT: [u8; 3] = [48, 207, 48];

/// The ambient racers' on the World Map.
pub const MAP_RACER_TINT: [u8; 3] = [207, 128, 48];

/// The player's arrow's and the racers' half sizes in a HUD package,
/// pixels.
pub fn arrow_halves(package: &str) -> [[f32; 2]; 2] {
    match package {
        "HUD_Short_Track.fng" | "HUD_Drift.fng" => [[10.0 * UNIT; 2]; 2],
        _ => [[6.25 * UNIT, 8.25 * UNIT], [6.25 * UNIT, 8.0 * UNIT]],
    }
}

/// An opponent's arrow on a race's map (N34): its HUD package's own colour,
/// `HUD_SingleRace`'s (207, 128, 48) and `HUD_Short_Track`'s and
/// `HUD_Drift`'s (170, 128, 0), the leader's alpha 255 and every other's
/// 128 (`0x4AC460`); `None` for a package with no opponents' arrow (the
/// drag's).
pub fn opponent_tint(package: &str, rank: u32) -> Option<[u8; 4]> {
    opponent_tint_of(package, Some(rank))
}

/// [`opponent_tint`] for a car that may have no participant (`0x4AC460`):
/// free roam's ambient racers outside an outrun are left untinted, opaque
/// (S13_STEP4 Task 5).
pub fn opponent_tint_of(package: &str, rank: Option<u32>) -> Option<[u8; 4]> {
    let [r, g, b] = match package {
        "HUD_SingleRace.fng" | "2PHudTop.fng" | "2PHudTop_DRIFT.fng" | "2PHudTop_OUTRUN.fng" => {
            [207, 128, 48]
        }
        "HUD_Short_Track.fng" | "HUD_Drift.fng" => [170, 128, 0],
        _ => return None,
    };
    Some([
        r,
        g,
        b,
        if rank.is_none_or(|rank| rank == 1) {
            255
        } else {
            128
        },
    ])
}

/// The ring (`TrackMapTargetRing`): `MINIMAP_BORDER` four times, 128 units
/// square and 16 off the disc's centre each way, turned a quarter apart;
/// its band runs from the disc's rim outwards, under the map. Street X's
/// and the drift's HUD packages have it a unit to the right.
pub fn border(package: &str) -> [[f32; 4]; 24] {
    use std::f32::consts::{FRAC_PI_2, PI};
    let right = match package {
        "HUD_Short_Track.fng" | "HUD_Drift.fng" => 1.0,
        _ => 0.0,
    };
    let quarters = [
        ([-16.0, 16.0], -FRAC_PI_2),
        ([16.0, 16.0], PI),
        ([-16.0, -16.0], 0.0),
        ([16.0, -16.0], FRAC_PI_2),
    ];
    let mut out = [[0.0; 4]; 24];
    for (quarter, ([x, y], angle)) in out.chunks_exact_mut(6).zip(quarters) {
        quarter.copy_from_slice(&turned_quad(
            [CENTRE[0] + (x + right) * UNIT, CENTRE[1] + y * UNIT],
            [64.0 * UNIT; 2],
            angle,
        ));
    }
    out
}

/// The ring's alpha.
pub const BORDER_ALPHA: u8 = 100;

/// The World Map's view (the original's `UI_InGame_WorldMap.fng`): the
/// map north up in a screen rectangle, `metres_per_pixel` of world a pixel,
/// around `centre`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AreaView {
    pub calibration: Calibration,
    pub centre: [f32; 2],
    pub metres_per_pixel: f32,
    /// Left, top, right, bottom, in screen pixels.
    pub rect: [f32; 4],
}

impl AreaView {
    /// A world point on the screen.
    pub fn screen_of(&self, world: [f32; 2]) -> [f32; 2] {
        let [left, top, right, bottom] = self.rect;
        [
            (left + right) * 0.5 + (world[0] - self.centre[0]) / self.metres_per_pixel,
            (top + bottom) * 0.5 - (world[1] - self.centre[1]) / self.metres_per_pixel,
        ]
    }

    /// The world point under a screen point.
    pub fn world_at(&self, screen: [f32; 2]) -> [f32; 2] {
        let [left, top, right, bottom] = self.rect;
        [
            self.centre[0] + (screen[0] - (left + right) * 0.5) * self.metres_per_pixel,
            self.centre[1] - (screen[1] - (top + bottom) * 0.5) * self.metres_per_pixel,
        ]
    }

    pub fn contains(&self, screen: [f32; 2]) -> bool {
        let [left, top, right, bottom] = self.rect;
        (left..=right).contains(&screen[0]) && (top..=bottom).contains(&screen[1])
    }

    /// The rectangle as two triangles of `(screen x, screen y, u, v)`.
    pub fn quad(&self) -> [[f32; 4]; 6] {
        let [left, top, right, bottom] = self.rect;
        let corner = |x: f32, y: f32| {
            let [wx, wy] = self.world_at([x, y]);
            let [u, v] = self.calibration.uv(wx, wy);
            [x, y, u, v]
        };
        let (a, b, c, d) = (
            corner(left, top),
            corner(right, top),
            corner(right, bottom),
            corner(left, bottom),
        );
        [a, b, c, a, c, d]
    }
}

#[cfg(test)]
mod tests {

    use super::*;

    const FREE_ROAM: Calibration = Calibration {
        left: -3425.43,
        top: 3287.26,
        width: 5633.16,
        zoom: 1.5,
    };

    /// The record the HUD reads, out of the shipped bundle.
    #[test]
    fn track_4000_reads_back_its_calibration() {
        let Some(bundle) = ["../nfsu2/GLOBAL/GLOBALB.BUN"]
            .iter()
            .find_map(|path| std::fs::read(path).ok())
        else {
            return;
        };
        let found = find_calibration(&bundle, FREE_ROAM_TRACK).expect("track 4000");
        assert!((found.left - FREE_ROAM.left).abs() < 0.01, "{found:?}");
        assert!((found.top - FREE_ROAM.top).abs() < 0.01, "{found:?}");
        assert!((found.width - FREE_ROAM.width).abs() < 0.01, "{found:?}");
        assert!((found.zoom - FREE_ROAM.zoom).abs() < 1e-4, "{found:?}");
        assert!((found.window_metres() - 1126.6).abs() < 0.5);
    }

    /// The spawn lies inside the texture, and the texture's corners are
    /// where the record says.
    #[test]
    fn the_calibration_maps_the_city_onto_the_texture() {
        let [u, v] = FREE_ROAM.uv(663.6, -111.0);
        assert!(
            (0.0..1.0).contains(&u) && (0.0..1.0).contains(&v),
            "{u} {v}"
        );
        assert_eq!(FREE_ROAM.uv(FREE_ROAM.left, FREE_ROAM.top), [0.0, 0.0]);
    }

    /// A shop near the car sits where it is on the disc; one across the city
    /// is pinned just outside the rim along its bearing (`0x4CA840`); the
    /// tints are the package's (FENG.md 4.5), the uniques' none.
    #[test]
    fn a_shop_icon_sits_on_the_disc_or_is_pinned_at_its_rim() {
        let view = View {
            calibration: FREE_ROAM,
            centre: [0.0, 0.0],
            up: std::f32::consts::FRAC_PI_2,
        };
        let near = FREE_ROAM.metres_per_pixel() * 20.0;
        let [x, y] = view.icon_at([0.0, near], 1.0).unwrap();
        assert!((x - CENTRE[0]).abs() < 0.01 && (y - (CENTRE[1] - 20.0)).abs() < 0.01);
        let [x, y] = view.icon_at([1100.0, 0.0], 1.0).unwrap();
        assert!((x - (CENTRE[0] + ICON_PIN_SHARE * 2.0 * RADIUS)).abs() < 0.01);
        assert!((y - CENTRE[1]).abs() < 0.01);
        // Past the window's width nothing is drawn, but for the reach the
        // GPS, stage 0 and a magazine's task give free roam.
        assert_eq!(view.icon_at([1150.0, 0.0], 1.0), None);
        assert!(view.icon_at([3000.0, 0.0], 10.0).is_some());
        for racing in [false, true] {
            assert_eq!(icon_reach(racing, false, false, false), 1.0);
        }
        assert_eq!(icon_reach(true, true, true, true), 1.0);
        assert_eq!(icon_reach(false, true, false, false), 10.0);
        assert_eq!(icon_reach(false, false, true, false), 10.0);
        assert_eq!(icon_reach(false, false, false, true), 10.0);
        assert!((ICON_SIZE - 16.43).abs() < 0.01);
        use crate::shops::ShopKind;
        assert_eq!(shop_tint(ShopKind::Performance), Some([43, 100, 164]));
        assert_eq!(shop_tint(ShopKind::Uniques), None);
    }

    const HUDS: [(&str, &str); 3] = [
        ("GLOBAL/InGameFreeRoam.bun", "HUD_SingleRace.fng"),
        ("GLOBAL/InGameRace.bun", "HUD_Short_Track.fng"),
        ("GLOBAL/InGameDrift.bun", "HUD_Drift.fng"),
    ];

    /// The ring, the north marker, the arrows and the GPS's rings as the
    /// packages' own quads stand about the disc's centre.
    #[test]
    fn the_pieces_are_the_packages() {
        use crate::feng;
        let strings = crate::language::Strings::default();
        for (bundle, name) in HUDS {
            let Some(package) = feng::rest_check::package(bundle, name) else {
                return;
            };
            let named = |name: &str| package.objects[package.named(name)[0]].clone();
            // A piece's corners as pixels of the disc, each with its u and v.
            let drawn = |hash: u32, changes: &feng::Changes| -> Vec<feng::Quad> {
                let mut changes = changes.clone();
                changes.only = Some([hash].into());
                feng::quads(&package, &changes, &Default::default(), &strings)
            };
            // Street X's and the drift's disc stands a unit lower.
            let map = &package.objects[package.named("TRACK2000_MAP")[0]].rest_words;
            let middle = [7, 8].map(|k| f32::from_bits(map[k]));
            assert!((middle[0] + 223.0).abs() < 0.1 && (middle[1] - 142.5).abs() < 0.6);
            let on_disc = |[x, y]: [f32; 2]| {
                [
                    CENTRE[0] + (x - 320.0 - middle[0]) * UNIT,
                    CENTRE[1] + (y - 240.0 - middle[1]) * UNIT,
                ]
            };
            // A unit or two under the object's, through its groups.
            let near = |quad: &feng::Quad, tint: [u8; 4]| {
                let drawn = quad.colours[0];
                assert!(
                    drawn.iter().zip(tint).all(|(a, b)| a.abs_diff(b) <= 2),
                    "{name} {drawn:?} {tint:?}"
                );
            };
            let same = |ours: &[[f32; 4]; 6], quad: &feng::Quad| {
                let corners = quad.corners.map(on_disc);
                let [u0, v0, u1, v1] = quad.uv;
                for vertex in ours {
                    let at = corners
                        .iter()
                        .position(|c| (c[0] - vertex[0]).hypot(c[1] - vertex[1]) < 0.02)
                        .unwrap_or_else(|| panic!("{name} {vertex:?} {corners:?}"));
                    let uv = [[u0, v0], [u1, v0], [u1, v1], [u0, v1]][at];
                    assert!(
                        (uv[0] - vertex[2]).abs() < 0.01 && (uv[1] - vertex[3]).abs() < 0.01,
                        "{name} {vertex:?} {uv:?}"
                    );
                }
            };
            let none = feng::Changes::default();
            let ring = drawn(feng::feng_hash("TRACKMAPTARGETRING"), &none);
            assert_eq!(ring.len(), 4);
            for (ours, quad) in border(name).chunks_exact(6).zip(&ring) {
                same(ours.try_into().unwrap(), quad);
                near(quad, [255, 255, 255, BORDER_ALPHA]);
            }
            let north_up = View {
                calibration: FREE_ROAM,
                centre: [0.0, 0.0],
                up: std::f32::consts::FRAC_PI_2,
            };
            for degrees in [0.0f32, 65.0, -120.0] {
                let mut changes = feng::Changes::default();
                let north = feng::feng_hash("MINIMAP_NORTH_INDICATOR");
                changes.by_hash.entry(north).or_default().rotation = Some(degrees);
                let quads = drawn(north, &changes);
                let view = View {
                    up: north_up.up + degrees.to_radians(),
                    ..north_up
                };
                same(&view.north(), &quads[0]);
                near(&quads[0], NORTH_TINT);
            }
            let size = |object: &feng::Object| {
                [14, 15].map(|k| f32::from_bits(object.rest_words[k]) * 0.5 * UNIT)
            };
            let colour = |object: &feng::Object| [2, 1, 0, 3].map(|k| object.rest_words[k] as u8);
            let [player, racer] = arrow_halves(name);
            let own = named("PLAYERCARINDICATOR_1");
            assert_eq!(
                (size(&own), colour(&own)[..3].to_vec()),
                (player, PLAYER_TINT.to_vec())
            );
            let other = named("AIRACERINDICATOR_0");
            assert_eq!(size(&other), racer);
            assert_eq!(Some(colour(&other)), opponent_tint(name, 1));
            // The target's group at the disc's centre, its rings on their
            // loop; the test tracks' packages have none, nor any GPS.
            let group = 0x697D_2BCA;
            if name != "HUD_SingleRace.fng" {
                assert!(!package.objects.iter().any(|o| o.hash == group));
                continue;
            }
            for t in [0.0f32, 100.0, 300.0, 650.0, 1000.0, 1350.0, 1590.0, 1700.0] {
                let mut changes = feng::Changes::default();
                let object = changes.by_hash.entry(group).or_default();
                object.hidden = Some(false);
                object.position = Some([-223.0, 142.0]);
                for ring in TARGET_RINGS {
                    changes.by_hash.entry(ring).or_default().script =
                        Some((feng::feng_hash("PULSE"), t));
                }
                let quads = drawn(group, &changes);
                for ring in 0..2 {
                    let (half, alpha) = target_ring(ring, t);
                    let quad = quads
                        .iter()
                        .find(|quad| package.objects[quad.object].hash == TARGET_RINGS[ring]);
                    let Some(quad) = quad else {
                        assert!(alpha <= 2, "{name} {ring} {t} {alpha}");
                        continue;
                    };
                    let width = quad.corners[1][0] - quad.corners[0][0];
                    assert!(
                        (width * 0.5 * UNIT - half).abs() < 0.05,
                        "{name} {ring} {t} {width} {half}"
                    );
                    let [r, g, b] = TARGET_TINT;
                    near(quad, [r, g, b, alpha]);
                }
            }
        }
    }

    /// The disc's order is the packages': the ring under the map, the map
    /// under every icon, and the player's arrow, the north marker and the
    /// GPS's target over them, in that order.
    #[test]
    fn the_disc_is_drawn_in_the_packages_order() {
        for (bundle, name) in HUDS {
            let Some(package) = crate::feng::rest_check::package(bundle, name) else {
                return;
            };
            let order = package.drawing_order();
            assert_eq!(order.len(), package.objects.len());
            let place = |hash: u32| {
                order
                    .iter()
                    .rposition(|&object| package.objects[object].hash == hash)
                    .unwrap_or_else(|| panic!("{name} {hash:08X}"))
            };
            let named = |name: &str| place(crate::feng::feng_hash(name));
            let mut last = named("MINIMAP_BORDER");
            let mut over = vec![
                named("TRACK2000_MAP"),
                named("AIRACERINDICATOR_0"),
                named("PLAYERCARINDICATOR_1"),
                named("MINIMAP_NORTH_INDICATOR"),
            ];
            if name == "HUD_SingleRace.fng" {
                over.extend(TARGET_RINGS.map(place));
                // The filter note between the ring and the map.
                over.splice(0..0, [0x053A_5193, 0x0D94_B769].map(place));
            }
            for next in over {
                assert!(last < next, "{name}");
                last = next;
            }
        }
    }

    /// Free roam's indicators: the racers first, then the showcases, the
    /// races and the shops interleaved as the package holds them, and no
    /// more of a kind than it has.
    #[test]
    fn the_icons_stand_in_their_own_places() {
        let Some(package) =
            crate::feng::rest_check::package("GLOBAL/InGameFreeRoam.bun", "HUD_SingleRace.fng")
        else {
            return;
        };
        let order = IconOrder::read(&package, HUD_POOL);
        assert_eq!(order.racers()[..8], [0, 1, 2, 5, 4, 3, 6, 7]);
        assert_eq!(order.racers()[8], usize::MAX);
        let rank = |feature, index| order.rank(feature, index);
        assert!(rank(RACER, 6) < rank(5, 0) && rank(5, 6) < rank(12, 0));
        assert!(rank(12, 0) < rank(13, 0) && rank(15, 0) < rank(12, 1));
        assert!(rank(15, 2) < rank(6, 0) && rank(6, 0) < rank(12, 3));
        // Six circuits and eight of U.R.L.'s nine.
        assert!(rank(12, 5).is_some() && rank(12, 6).is_none());
        assert!(rank(17, 7).is_some() && rank(17, 8).is_none());
        let key = |feature, shown, event, zone_hash| Key {
            key_type: 0,
            feature,
            sponsor: false,
            event,
            shown,
            zone_hash,
            place: [0.0; 2],
        };
        // A race that does not show takes no indicator, a shop that does
        // not does; the seventh circuit has none left.
        let mut keys = vec![key(12, false, true, 1), key(6, false, false, 2)];
        keys.push(key(6, true, false, 3));
        keys.extend((0..7).map(|n| key(12, true, true, 10 + n)));
        keys.push(key(5, true, false, 4));
        let drawn = icons(Some(&order), keys.iter().copied());
        let zones: Vec<u32> = drawn.iter().map(|icon| icon.zone_hash).collect();
        assert_eq!(zones, [4, 10, 11, 12, 3, 13, 14, 15]);
        assert_eq!(drawn[0].tint, [210, 195, 25]);
        assert_eq!((drawn[4].tint, drawn[4].art), ([91, 2, 125], 3));
        assert_eq!(drawn[4].rank, order.rank(6, 1).unwrap());
        assert_eq!(icons(None, keys.iter().copied()).len(), 9);
        // The star's own script colours it.
        let star = &package.objects[package.named("SHOWCASEINDICATOR_0")[0]];
        let words = star.scripted_at(star.script(crate::feng::feng_hash("Static")).unwrap(), 0.0);
        assert_eq!([words[2], words[1], words[0]], [210, 195, 25]);
    }

    /// The World Map's: the image, the racers, the icons (their indicators
    /// from 1), the car, then the picked place's rings and the legend.
    #[test]
    fn the_world_maps_icons_stand_in_their_own_places() {
        let Some(package) =
            crate::feng::rest_check::package("GLOBAL/GLOBALB.BUN", "UI_InGame_WorldMap.fng")
        else {
            return;
        };
        let order = IconOrder::read(&package, MAP_POOL);
        assert_eq!(order.racers()[..4], [0, 1, 2, usize::MAX]);
        let rank = |feature, index| order.rank(feature, index);
        assert!(rank(RACER, 2) < rank(5, 0) && rank(5, 1) < rank(12, 1));
        // The race and shop kinds' first is index 1; U.R.L.'s last is 9.
        assert!(rank(7, 0).is_none() && rank(7, 1).is_some() && rank(17, 9).is_some());
        assert!(rank(18, 3) > rank(16, 8) && rank(18, 4).is_none());
        let mut taken = Taken::from(1);
        assert_eq!([taken.next(12), taken.next(12), taken.next(7)], [1, 2, 1]);
        let over = over_the_car(&package);
        let first = |hash: u32| {
            package
                .objects
                .iter()
                .position(|object| object.hash == hash)
                .unwrap()
        };
        for ring in TARGET_RINGS {
            assert!(over[first(ring)]);
        }
        assert!(over[package.named("DATA_A_1")[0]]);
        assert!(!over[package.named("TRACK2000_MAP")[0]] && !over[first(MAP_CAR)]);
        assert!(!over[package.named("SUVEVENTINDICATOR_3")[0]]);
        for (name, tint) in [
            ("AIRACERINDICATOR_0", MAP_RACER_TINT),
            ("SHOWCASEINDICATOR_1", career_icon(5, false).unwrap().0),
        ] {
            let words = &package.objects[package.named(name)[0]].rest_words;
            assert_eq!([words[2], words[1], words[0]].map(|w| w as u8), tint);
        }
    }

    /// North up: a point north of the car is straight up the disc, one
    /// east of it to the right; turned with a car heading east, the east
    /// point goes up.
    #[test]
    fn the_view_turns_with_its_up() {
        let north_up = View {
            calibration: FREE_ROAM,
            centre: [100.0, 200.0],
            up: std::f32::consts::FRAC_PI_2,
        };
        let metres = FREE_ROAM.metres_per_pixel() * 10.0;
        let north = north_up.screen_of([100.0, 200.0 + metres]);
        assert!(
            north[0].abs() < 1e-3 && (north[1] + 10.0).abs() < 1e-3,
            "{north:?}"
        );
        let east = north_up.screen_of([100.0 + metres, 200.0]);
        assert!(
            (east[0] - 10.0).abs() < 1e-3 && east[1].abs() < 1e-3,
            "{east:?}"
        );
        let heading_east = View {
            up: 0.0,
            ..north_up
        };
        let east = heading_east.screen_of([100.0 + metres, 200.0]);
        assert!(
            east[0].abs() < 1e-3 && (east[1] + 10.0).abs() < 1e-3,
            "{east:?}"
        );
        // And the inverse holds.
        let back = heading_east.world_at(east);
        assert!((back[0] - 100.0 - metres).abs() < 1e-2 && (back[1] - 200.0).abs() < 1e-2);
        assert!(north_up.north_on_screen().abs() < 1e-6);
    }

    /// The World Map's view: the centre in the middle of its rectangle,
    /// north up, east right, and its UVs the calibration's.
    #[test]
    fn the_world_map_is_north_up_around_its_centre() {
        let view = AreaView {
            calibration: FREE_ROAM,
            centre: [663.6, -111.0],
            metres_per_pixel: 4.0,
            rect: [100.0, 50.0, 500.0, 450.0],
        };
        assert_eq!(view.screen_of([663.6, -111.0]), [300.0, 250.0]);
        let north_east = view.screen_of([663.6 + 40.0, -111.0 + 80.0]);
        assert!((north_east[0] - 310.0).abs() < 1e-3 && (north_east[1] - 230.0).abs() < 1e-3);
        assert!(view.contains([300.0, 250.0]) && !view.contains([99.0, 250.0]));
        let quad = view.quad();
        let [u, v] = FREE_ROAM.uv(663.6 - 800.0, -111.0 + 800.0);
        assert!((quad[0][2] - u).abs() < 1e-6 && (quad[0][3] - v).abs() < 1e-6);
        let back = view.world_at(north_east);
        assert!((back[0] - 703.6).abs() < 1e-2 && (back[1] + 31.0).abs() < 1e-2);
    }

    /// The fan covers the disc from its centre, and its UVs at the centre
    /// are the car's.
    #[test]
    fn the_fan_is_centred_on_the_car() {
        let view = View {
            calibration: FREE_ROAM,
            centre: [663.6, -111.0],
            up: 0.7,
        };
        let fan = view.fan();
        assert_eq!(fan.len(), SEGMENTS * 3);
        let [u, v] = FREE_ROAM.uv(663.6, -111.0);
        assert!((fan[0][2] - u).abs() < 1e-5 && (fan[0][3] - v).abs() < 1e-5);
        for corner in fan.iter().skip(1).step_by(3) {
            let r = (corner[0] - CENTRE[0]).hypot(corner[1] - CENTRE[1]);
            assert!((r - RADIUS).abs() < 1e-3);
        }
    }
}
