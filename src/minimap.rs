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
/// 0.55 of the window across (`0x4CA840`), just outside the rim.
pub const ICON_PIN_SHARE: f32 = 0.55;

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

impl View {
    /// Where an icon for a world point goes on the screen: its place on the
    /// disc, or pinned at [`ICON_PIN_SHARE`] of the window along its bearing
    /// when it is farther out.
    pub fn icon_at(&self, world: [f32; 2]) -> [f32; 2] {
        let [x, y] = self.screen_of(world);
        let reach = (x * x + y * y).sqrt();
        let pin = ICON_PIN_SHARE * 2.0 * RADIUS;
        let scale = if reach > pin { pin / reach } else { 1.0 };
        [CENTRE[0] + x * scale, CENTRE[1] + y * scale]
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

/// The ring: `MINIMAP_BORDER` holds its top-left quarter, the arc's centre
/// at the texture's bottom-right corner; the other three are it mirrored.
pub fn border() -> Vec<[f32; 4]> {
    let [cx, cy] = CENTRE;
    let r = RADIUS;
    let quarter = |x0: f32, y0: f32, flip_u: bool, flip_v: bool| {
        let u = |at: f32| if flip_u { 1.0 - at } else { at };
        let v = |at: f32| if flip_v { 1.0 - at } else { at };
        let a = [x0, y0, u(0.0), v(0.0)];
        let b = [x0 + r, y0, u(1.0), v(0.0)];
        let c = [x0 + r, y0 + r, u(1.0), v(1.0)];
        let d = [x0, y0 + r, u(0.0), v(1.0)];
        [a, b, c, a, c, d]
    };
    [
        quarter(cx - r, cy - r, false, false),
        quarter(cx, cy - r, true, false),
        quarter(cx - r, cy, false, true),
        quarter(cx, cy, true, true),
    ]
    .into_iter()
    .flatten()
    .collect()
}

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
        let [x, y] = view.icon_at([0.0, near]);
        assert!((x - CENTRE[0]).abs() < 0.01 && (y - (CENTRE[1] - 20.0)).abs() < 0.01);
        let [x, y] = view.icon_at([3000.0, 0.0]);
        assert!((x - (CENTRE[0] + ICON_PIN_SHARE * 2.0 * RADIUS)).abs() < 0.01);
        assert!((y - CENTRE[1]).abs() < 0.01);
        assert!((ICON_SIZE - 16.43).abs() < 0.01);
        use crate::shops::ShopKind;
        assert_eq!(shop_tint(ShopKind::Performance), Some([43, 100, 164]));
        assert_eq!(shop_tint(ShopKind::Uniques), None);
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
