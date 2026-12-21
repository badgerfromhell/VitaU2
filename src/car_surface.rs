//! The surface under a wheel (item 66: dirt and grass): how the original
//! finds it, and what it changes.
//!
//! **Which surface.** A wheel's surface index (`Wheel+0x114`, written at
//! `0x59D01C`) is what the world's surface query hands back (`0x5E72E0`): the
//! byte at `+0x0B` of the plane record it caches for the `0x34134` polygon
//! under the wheel, which `0x5D7F10` copies from the polygon's third byte,
//! the low byte of the runtime's `CollisionPolygon::flags`. No polygon, and
//! the query says road (1). A drag puts every wheel of the player's car on
//! road (`0x59D250`, under the suspension `0x5A8790`); the simpler wheel of
//! `0x59CB90` (`0x59EC80`, `0x5A2B60`) is put on road in a drag or Street X
//! (`0x59CF65`). A drift race keeps the polygon's own, which its points
//! count (`drift_score`). Bayview's up-facing polygons (`surfaceprobe
//! --census`): road 2.38 km2, sidewalk 0.39, dirt 0.19, cobblestone 0.06,
//! grass 0.04, and some rough road, wood, gravel and deep water.
//!
//! **The table** (`0x800EE0 + i x 0x98`, 29 rows, generated from the
//! executable by `tools/research-turbo/surfacerust.py`): the tyre's circle
//! and sliding grip (`0x59D600`, `0x5A8280`), the wheel's drag (`0x59D350`),
//! the aero drag's factor, averaged over the wheels down (`0x5A49A0`, 5 on
//! grass), a priority that picks one of two surfaces (`0x592C10`), the skid
//! mark's texture, and four effect groups with their ranges: `DRIVE_OVER` and
//! `DRIVE_OVER2` by the car's speed in mph, the skid smoke by the slide and
//! the spew by the wheelspin, both in m/s (`0x5F5730`, `SKIDS.md` 2), and
//! the camera shake's rate and roughness (`0x452ED0`). Grass's
//! `DRIVE_OVER2` names `XETT_XETT_GRASS_DR`, a group no bundle has: the
//! original shows nothing there, and neither does this.

/// Road, what the query says with nothing under it.
pub const ROAD: u8 = 1;
/// Puddle: its marks are laid clear (`0x59DBB0`: alpha 0).
pub const PUDDLE: u8 = 13;

/// One row of the table.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Surface {
    /// `+0x00`, by pointer.
    pub name: &'static str,
    /// `+0x10`: the skid mark's texture, none on water and the walls.
    pub skid: Option<&'static str>,
    /// `+0x24`: the friction circle's grip factor.
    pub circle: f32,
    /// `+0x28`: the sliding grip's.
    pub slide: f32,
    /// `+0x2C`: the wheel's drag.
    pub drag: f32,
    /// `+0x30`: the aero drag's, averaged over the wheels down.
    pub aero: f32,
    /// `+0x34`: which of two surfaces counts (`0x592C10`: the higher).
    pub priority: f32,
    /// `+0x18`, `+0x1C`: the camera shake's rate and roughness over it,
    /// averaged over the four wheels (`0x452ED0`, `camera_shake`).
    pub shake_rate: f32,
    pub shake: f32,
    /// `+0x44`, `+0x50`: the car's drive-over effects (CARFX 1, 2) and the
    /// speeds, mph, over which they grow.
    pub drive_over: Option<(&'static str, f32, f32)>,
    pub drive_over2: Option<(&'static str, f32, f32)>,
    /// `+0x5C`: the skid smoke (CARFX 3) and its slide speeds, m/s.
    pub skid_smoke: Option<(&'static str, f32, f32)>,
    /// `+0x68`: the rear wheels' spew (CARFX 4) and its wheelspin, m/s.
    pub spew: Option<(&'static str, f32, f32)>,
    /// `+0x74`: the bottom-out (CARFX 5, `0x5F5730`) by the wheels'
    /// full-bump impulses summed, t m/s.
    pub bottom_out: Option<(&'static str, f32, f32)>,
    /// `+0x80`: a contact's hit (`0x5A9620`, slot 5) by its impulse,
    /// t m/s.
    pub hit: Option<(&'static str, f32, f32)>,
    /// `+0x8C`: a contact's scrape (slot 6) by its slide, m/s.
    pub scrape: Option<(&'static str, f32, f32)>,
}

/// The table, index 0 unused.
pub const SURFACES: [Surface; 29] = [
    // 0
    Surface {
        name: "NONE",
        skid: None,
        circle: 1.0,
        slide: 1.0,
        drag: 1.0,
        aero: 1.0,
        priority: 0.1,
        shake_rate: 1.0,
        shake: 0.0,
        drive_over: None,
        drive_over2: None,
        skid_smoke: None,
        spew: None,
        bottom_out: None,
        hit: None,
        scrape: None,
    },
    // 1
    Surface {
        name: "ROAD",
        skid: Some("SKID_ROAD"),
        circle: 1.0,
        slide: 1.0,
        drag: 1.0,
        aero: 1.0,
        priority: 0.1,
        shake_rate: 1.0,
        shake: 0.0,
        drive_over: Some(("XETT_ROAD_DR", 20.0, 100.0)),
        drive_over2: None,
        skid_smoke: Some(("XETT_ROAD_SK", 5.0, 40.0)),
        spew: Some(("XETT_ROAD_SP", 2.0, 200.0)),
        bottom_out: Some(("XEBO_ROAD", 1.0, 2.0)),
        hit: Some(("XEBO_ROAD", 10.0, 15.0)),
        scrape: Some(("XECS_SOLID_WALL", 5.0, 50.0)),
    },
    // 2
    Surface {
        name: "ROAD_WET",
        skid: Some("SKID_ROAD"),
        circle: 1.0,
        slide: 1.0,
        drag: 1.0,
        aero: 1.0,
        priority: 0.1,
        shake_rate: 1.0,
        shake: 0.0,
        drive_over: Some(("XETT_ROAD_DR", 20.0, 100.0)),
        drive_over2: None,
        skid_smoke: Some(("XETT_ROAD_SK", 5.0, 40.0)),
        spew: Some(("XETT_ROAD_SP", 2.0, 200.0)),
        bottom_out: Some(("XEBO_ROAD", 1.0, 2.0)),
        hit: None,
        scrape: None,
    },
    // 3
    Surface {
        name: "ROAD_DRIFT",
        skid: Some("SKID_ROAD"),
        circle: 1.0,
        slide: 1.0,
        drag: 1.0,
        aero: 1.0,
        priority: 0.1,
        shake_rate: 1.0,
        shake: 0.0,
        drive_over: Some(("XETT_ROAD_DR", 20.0, 100.0)),
        drive_over2: None,
        skid_smoke: Some(("XETT_ROAD_SK", 5.0, 40.0)),
        spew: Some(("XETT_ROAD_SP", 2.0, 200.0)),
        bottom_out: Some(("XEBO_ROAD", 1.0, 2.0)),
        hit: None,
        scrape: None,
    },
    // 4
    Surface {
        name: "ROAD_SMOKE_1",
        skid: Some("SKID_ROAD"),
        circle: 1.0,
        slide: 1.0,
        drag: 1.0,
        aero: 1.0,
        priority: 0.1,
        shake_rate: 1.0,
        shake: 0.0,
        drive_over: None,
        drive_over2: None,
        skid_smoke: Some(("XEM_ROADSKBLUE", 5.0, 40.0)),
        spew: None,
        bottom_out: Some(("XEBO_ROAD", 1.0, 2.0)),
        hit: None,
        scrape: None,
    },
    // 5
    Surface {
        name: "ROAD_SMOKE_2",
        skid: Some("SKID_ROAD"),
        circle: 1.0,
        slide: 1.0,
        drag: 1.0,
        aero: 1.0,
        priority: 0.1,
        shake_rate: 1.0,
        shake: 0.0,
        drive_over: None,
        drive_over2: None,
        skid_smoke: Some(("XEM_ROADSKYELW", 5.0, 40.0)),
        spew: None,
        bottom_out: Some(("XEBO_ROAD", 1.0, 2.0)),
        hit: None,
        scrape: None,
    },
    // 6
    Surface {
        name: "ROAD_SMOKE_3",
        skid: Some("SKID_ROAD"),
        circle: 1.0,
        slide: 1.0,
        drag: 1.0,
        aero: 1.0,
        priority: 0.1,
        shake_rate: 1.0,
        shake: 0.0,
        drive_over: None,
        drive_over2: None,
        skid_smoke: Some(("XEM_ROADSKRED", 5.0, 40.0)),
        spew: None,
        bottom_out: Some(("XEBO_ROAD", 1.0, 2.0)),
        hit: None,
        scrape: None,
    },
    // 7
    Surface {
        name: "ROAD_BRIDGE",
        skid: Some("SKID_ROAD"),
        circle: 1.0,
        slide: 1.0,
        drag: 1.0,
        aero: 1.0,
        priority: 0.1,
        shake_rate: 1.0,
        shake: 0.0,
        drive_over: Some(("XETT_ROAD_DR", 20.0, 100.0)),
        drive_over2: None,
        skid_smoke: Some(("XETT_ROAD_SK", 5.0, 40.0)),
        spew: Some(("XETT_ROAD_SP", 2.0, 200.0)),
        bottom_out: Some(("XEBO_ROAD", 1.0, 2.0)),
        hit: None,
        scrape: None,
    },
    // 8
    Surface {
        name: "DIRT",
        skid: Some("SKID_DIRT"),
        circle: 0.97,
        slide: 0.957875,
        drag: 1.0,
        aero: 1.0,
        priority: 0.5,
        shake_rate: 1.0,
        shake: 0.05,
        drive_over: None,
        drive_over2: Some(("XETT_DIRTRD_DR", 35.0, 100.0)),
        skid_smoke: Some(("XETT_DIRTRD_SK", 5.0, 20.0)),
        spew: Some(("XETT_DIRTRD_SP", 1.5, 10.0)),
        bottom_out: Some(("XEBO_DIRT", 1.0, 2.0)),
        hit: None,
        scrape: None,
    },
    // 9
    Surface {
        name: "GRAVEL",
        skid: Some("SKID_DIRT"),
        circle: 0.99,
        slide: 0.9813,
        drag: 1.0,
        aero: 1.0,
        priority: 0.2,
        shake_rate: 1.0,
        shake: 0.02,
        drive_over: None,
        drive_over2: Some(("XETT_DIRTRD_DR", 35.0, 100.0)),
        skid_smoke: Some(("XETT_DIRTRD_SK", 5.0, 20.0)),
        spew: Some(("XETT_DIRTRD_SP", 1.5, 10.0)),
        bottom_out: Some(("XEBO_DIRT", 1.0, 2.0)),
        hit: None,
        scrape: None,
    },
    // 10
    Surface {
        name: "ROUGH_ROAD",
        skid: Some("SKID_ROAD"),
        circle: 1.0,
        slide: 1.0,
        drag: 1.01,
        aero: 1.0,
        priority: 0.1,
        shake_rate: 1.0,
        shake: 0.02,
        drive_over: Some(("XETT_RRCSSW_DR", 15.0, 100.0)),
        drive_over2: None,
        skid_smoke: Some(("XETT_RRCSSW_SK", 5.0, 20.0)),
        spew: Some(("XETT_RRCSSW_SP", 2.0, 100.0)),
        bottom_out: Some(("XEBO_ROAD", 1.0, 2.0)),
        hit: None,
        scrape: None,
    },
    // 11
    Surface {
        name: "COBBLESTONE",
        skid: Some("SKID_ROAD"),
        circle: 1.0,
        slide: 1.0,
        drag: 1.02,
        aero: 1.0,
        priority: 0.1,
        shake_rate: 3.0,
        shake: 0.03,
        drive_over: Some(("XETT_RRCSSW_DR", 15.0, 100.0)),
        drive_over2: None,
        skid_smoke: Some(("XETT_RRCSSW_SK", 5.0, 20.0)),
        spew: Some(("XETT_RRCSSW_SP", 2.0, 100.0)),
        bottom_out: Some(("XEBO_ROAD", 1.0, 2.0)),
        hit: None,
        scrape: None,
    },
    // 12
    Surface {
        name: "STAIRS",
        skid: Some("SKID_ROAD"),
        circle: 1.0,
        slide: 1.0,
        drag: 1.02,
        aero: 1.0,
        priority: 0.1,
        shake_rate: 3.0,
        shake: 0.048,
        drive_over: Some(("XETT_RRCSSW_DR", 15.0, 100.0)),
        drive_over2: None,
        skid_smoke: Some(("XETT_RRCSSW_SK", 5.0, 20.0)),
        spew: Some(("XETT_RRCSSW_SP", 2.0, 100.0)),
        bottom_out: Some(("XEBO_ROAD", 1.0, 2.0)),
        hit: None,
        scrape: None,
    },
    // 13
    Surface {
        name: "PUDDLE",
        skid: Some("SKID_ROAD"),
        circle: 0.96,
        slide: 0.9513,
        drag: 1.1,
        aero: 1.0,
        priority: 1.0,
        shake_rate: 1.0,
        shake: 0.01,
        drive_over: Some(("XETT_PUDDLE_DRSL", 3.0, 30.0)),
        drive_over2: Some(("XETT_PUDDLE_DR", 35.0, 100.0)),
        skid_smoke: Some(("XETT_PUDDLE_SK", 5.0, 20.0)),
        spew: Some(("XETT_PUDDLE_SP", 1.0, 100.0)),
        bottom_out: None,
        hit: None,
        scrape: None,
    },
    // 14
    Surface {
        name: "DEEP_WATER",
        skid: None,
        circle: 0.96,
        slide: 0.948,
        drag: 1.5,
        aero: 1.0,
        priority: 1.0,
        shake_rate: 1.0,
        shake: 0.03,
        drive_over: Some(("XETT_DEEPWATER_DRSL", 3.0, 30.0)),
        drive_over2: Some(("XETT_DEEPWATER_DR", 35.0, 100.0)),
        skid_smoke: Some(("XETT_DEEPWATER_SK", 5.0, 20.0)),
        spew: Some(("XETT_DEEPWATER_SP", 1.0, 100.0)),
        bottom_out: None,
        hit: None,
        scrape: None,
    },
    // 15
    Surface {
        name: "GRASS",
        skid: Some("SKID_GRASS"),
        circle: 0.96,
        slide: 0.948,
        drag: 1.05,
        aero: 5.0,
        priority: 1.0,
        shake_rate: 1.0,
        shake: 0.05,
        drive_over: None,
        drive_over2: Some(("XETT_XETT_GRASS_DR", 35.0, 100.0)),
        skid_smoke: Some(("XETT_GRASS_SK", 5.0, 20.0)),
        spew: Some(("XETT_GRASS_SP", 2.0, 200.0)),
        bottom_out: Some(("XEBO_DIRT", 1.0, 2.0)),
        hit: Some(("XECS_GRASS", 15.0, 100.0)),
        scrape: Some(("XECS_GRASS", 15.0, 50.0)),
    },
    // 16
    Surface {
        name: "SIDEWALK",
        skid: Some("SKID_ROAD"),
        circle: 1.0,
        slide: 1.0,
        drag: 1.0,
        aero: 1.0,
        priority: 0.1,
        shake_rate: 1.1,
        shake: 0.03,
        drive_over: Some(("XETT_RRCSSW_DR", 15.0, 100.0)),
        drive_over2: None,
        skid_smoke: Some(("XETT_RRCSSW_SK", 5.0, 20.0)),
        spew: Some(("XETT_RRCSSW_SP", 2.0, 100.0)),
        bottom_out: Some(("XEBO_ROAD", 1.0, 2.0)),
        hit: None,
        scrape: None,
    },
    // 17
    Surface {
        name: "WOOD",
        skid: Some("SKID_ROAD"),
        circle: 1.0,
        slide: 1.0,
        drag: 1.0,
        aero: 1.0,
        priority: 0.5,
        shake_rate: 1.0,
        shake: 0.01,
        drive_over: None,
        drive_over2: None,
        skid_smoke: None,
        spew: None,
        bottom_out: None,
        hit: Some(("XECS_WOOD_WALL", 4.0, 15.0)),
        scrape: Some(("XECS_WOOD_WALL", 15.0, 50.0)),
    },
    // 18
    Surface {
        name: "PLASTIC",
        skid: Some("SKID_ROAD"),
        circle: 1.0,
        slide: 1.0,
        drag: 1.0,
        aero: 1.0,
        priority: 0.5,
        shake_rate: 1.0,
        shake: 0.01,
        drive_over: None,
        drive_over2: None,
        skid_smoke: None,
        spew: None,
        bottom_out: None,
        hit: Some(("XECS_PLASTIC_WALL", 4.0, 15.0)),
        scrape: Some(("XECS_PLASTIC_WALL", 15.0, 50.0)),
    },
    // 19
    Surface {
        name: "GLASS",
        skid: Some("SKID_ROAD"),
        circle: 1.0,
        slide: 1.0,
        drag: 1.0,
        aero: 1.0,
        priority: 0.5,
        shake_rate: 1.0,
        shake: 0.01,
        drive_over: None,
        drive_over2: None,
        skid_smoke: None,
        spew: None,
        bottom_out: None,
        hit: Some(("XECS_GLASS_WALL", 4.0, 15.0)),
        scrape: Some(("XECS_GLASS_WALL", 15.0, 50.0)),
    },
    // 20
    Surface {
        name: "SOLID_WALL",
        skid: None,
        circle: 1.0,
        slide: 1.0,
        drag: 1.0,
        aero: 1.0,
        priority: 0.1,
        shake_rate: 1.0,
        shake: 0.01,
        drive_over: None,
        drive_over2: None,
        skid_smoke: None,
        spew: None,
        bottom_out: None,
        hit: Some(("XECS_SOLID_WALL", 10.0, 15.0)),
        scrape: Some(("XECS_SOLID_WALL", 15.0, 50.0)),
    },
    // 21
    Surface {
        name: "SEE_THROUGH_WALL",
        skid: None,
        circle: 1.0,
        slide: 1.0,
        drag: 1.0,
        aero: 1.0,
        priority: 0.1,
        shake_rate: 1.0,
        shake: 0.01,
        drive_over: None,
        drive_over2: None,
        skid_smoke: None,
        spew: None,
        bottom_out: None,
        hit: None,
        scrape: None,
    },
    // 22
    Surface {
        name: "PLANT",
        skid: None,
        circle: 0.99,
        slide: 0.981,
        drag: 1.0,
        aero: 1.0,
        priority: 1.0,
        shake_rate: 1.0,
        shake: 0.0,
        drive_over: None,
        drive_over2: None,
        skid_smoke: None,
        spew: None,
        bottom_out: None,
        hit: None,
        scrape: None,
    },
    // 23
    Surface {
        name: "POST",
        skid: None,
        circle: 0.99,
        slide: 0.981,
        drag: 1.0,
        aero: 1.0,
        priority: 0.2,
        shake_rate: 1.0,
        shake: 0.0,
        drive_over: None,
        drive_over2: None,
        skid_smoke: None,
        spew: None,
        bottom_out: None,
        hit: None,
        scrape: None,
    },
    // 24
    Surface {
        name: "PILLAR",
        skid: None,
        circle: 0.99,
        slide: 0.981,
        drag: 1.0,
        aero: 1.0,
        priority: 0.2,
        shake_rate: 1.0,
        shake: 0.0,
        drive_over: None,
        drive_over2: None,
        skid_smoke: None,
        spew: None,
        bottom_out: None,
        hit: None,
        scrape: None,
    },
    // 25
    Surface {
        name: "METAL_GRATE",
        skid: None,
        circle: 0.99,
        slide: 0.9813,
        drag: 1.0,
        aero: 1.0,
        priority: 0.0,
        shake_rate: 1.0,
        shake: 0.0,
        drive_over: None,
        drive_over2: None,
        skid_smoke: None,
        spew: None,
        bottom_out: None,
        hit: None,
        scrape: None,
    },
    // 26
    Surface {
        name: "METAL",
        skid: None,
        circle: 0.99,
        slide: 0.981,
        drag: 1.0,
        aero: 1.0,
        priority: 0.2,
        shake_rate: 1.0,
        shake: 0.0,
        drive_over: None,
        drive_over2: None,
        skid_smoke: None,
        spew: None,
        bottom_out: None,
        hit: None,
        scrape: None,
    },
    // 27
    Surface {
        name: "CHAINLINK",
        skid: None,
        circle: 0.99,
        slide: 0.981,
        drag: 1.0,
        aero: 1.0,
        priority: 0.2,
        shake_rate: 1.0,
        shake: 0.0,
        drive_over: None,
        drive_over2: None,
        skid_smoke: None,
        spew: None,
        bottom_out: None,
        hit: None,
        scrape: None,
    },
    // 28
    Surface {
        name: "CAR",
        skid: None,
        circle: 0.99,
        slide: 0.9813,
        drag: 1.0,
        aero: 1.0,
        priority: 0.0,
        shake_rate: 1.0,
        shake: 0.0,
        drive_over: None,
        drive_over2: None,
        skid_smoke: None,
        spew: None,
        bottom_out: None,
        hit: Some(("XECI_CAR", 10.0, 15.0)),
        scrape: None,
    },
];

/// A surface's row; an index out of the table reads as road.
pub fn get(index: u8) -> &'static Surface {
    SURFACES
        .get(usize::from(index))
        .filter(|_| index != 0)
        .unwrap_or(&SURFACES[usize::from(ROAD)])
}

/// A `0x34134` polygon's surface, out of its flags word (`0x5D7F10`).
pub fn of_flags(flags: u16) -> u8 {
    match (flags & 0xFF) as u8 {
        index @ 1..=28 => index,
        _ => ROAD,
    }
}

/// `0x592C10`: of two surfaces the one with the higher priority, the first
/// on a tie.
pub fn dominant(first: u8, second: u8) -> u8 {
    if get(first).priority < get(second).priority {
        second
    } else {
        first
    }
}

/// `0x5A49A0`: the aero drag's factor, the surfaces' `+0x30` averaged over
/// the wheels down, 1 with none.
pub fn aero_factor(surfaces: [u8; 4], down: [bool; 4]) -> f32 {
    let count = down.iter().filter(|&&down| down).count();
    if count == 0 {
        return 1.0;
    }
    surfaces
        .iter()
        .zip(down)
        .filter(|(_, down)| *down)
        .map(|(&surface, _)| get(surface).aero)
        .sum::<f32>()
        / count as f32
}

/// What forces a wheel's surface to road (N43): a drag's flags
/// (`0x89E7D8` byte, `0x890108` word) and Street X's (`0x89E7E3` byte,
/// `0x89010C` word).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Forcing {
    pub drag: bool,
    pub street_x: bool,
}

/// `0x59D2BB..0x59D2D7`: the full wheel's surface, road in a drag only;
/// Street X keeps the polygon's.
pub fn full_wheel(surface: u8, forcing: Forcing) -> u8 {
    if forcing.drag {
        ROAD
    } else {
        surface
    }
}

/// `0x59CF65..0x59CF8E`: the simpler wheel's (`0x59CB90`), road in a drag
/// or Street X.
pub fn simple_wheel(surface: u8, forcing: Forcing) -> u8 {
    if forcing.drag || forcing.street_x {
        ROAD
    } else {
        surface
    }
}

/// `0x78435C`: the least `up . normal` the full wheel takes as ground.
pub const LEAST_FACING: f32 = f32::from_bits(0x3A83_126F);
/// `0x7A1EAC`: the height the full wheel returns off a face it rejects.
pub const REJECTED_HEIGHT: f32 = -100.0;

/// `0x59D2DD..0x59D30D`: a face turned under 0.001 of the way up is no
/// ground (surface 0, the height -100); equality is taken.
pub fn faces_up(dot: f32) -> bool {
    !(dot < LEAST_FACING)
}

/// Whether a surface is a road's or a pavement's: road in all its states
/// (wet, drift, the smoke's three, a bridge's), rough road, cobblestone and
/// sidewalk. Ours, for the safe road a reset comes back to (`main.rs`), as
/// the drawn world's road and pavement were before the wheels stood on the
/// original's polygons.
pub fn is_road(surface: u8) -> bool {
    matches!(surface, 1..=7 | 10 | 11 | 16)
}

/// An effect's intensity at `value` over its range, 0 to 1.
pub fn ramp(value: f32, (lo, hi): (f32, f32)) -> f32 {
    if hi <= lo {
        return f32::from(u8::from(value > lo));
    }
    ((value - lo) / (hi - lo)).clamp(0.0, 1.0)
}

/// The row a name hash names (`0x5D7B50`: the row whose name's
/// `bStringHash` it is), else 0, NONE: a prop's surface (`+0xD4`).
pub fn by_hash(hash: u32) -> u8 {
    SURFACES
        .iter()
        .position(|row| crate::car_parts_db::bstring_hash(row.name) == hash)
        .map_or(0, |index| index as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Item 211: a prop's surface by its hash (`0x5D7B50`).
    #[test]
    fn a_props_surface_is_its_rows() {
        let named = |hash: u32| SURFACES[usize::from(by_hash(hash))].name;
        assert_eq!(named(0x001E_F6F8), "WOOD");
        assert_eq!(named(0xD800_626F), "PLASTIC");
        assert_eq!(named(0x0343_7A52), "METAL");
        assert_eq!(by_hash(0x1234_5678), 0);
    }

    /// The road's surfaces by name: every road state, rough road,
    /// cobblestone and sidewalk; not dirt, gravel, grass, water or a wall.
    #[test]
    fn the_road_surfaces() {
        let road = SURFACES
            .iter()
            .enumerate()
            .filter(|&(index, _)| is_road(index as u8))
            .map(|(_, surface)| surface.name)
            .collect::<Vec<_>>();
        assert_eq!(
            road,
            [
                "ROAD",
                "ROAD_WET",
                "ROAD_DRIFT",
                "ROAD_SMOKE_1",
                "ROAD_SMOKE_2",
                "ROAD_SMOKE_3",
                "ROAD_BRIDGE",
                "ROUGH_ROAD",
                "COBBLESTONE",
                "SIDEWALK"
            ]
        );
        assert!(!is_road(0));
    }

    /// Dirt and grass as asked for: less grip, grass's
    /// extra drag, their own marks and dust; the road as it was.
    #[test]
    fn dirt_and_grass_are_their_own() {
        assert_eq!(SURFACES[8].name, "DIRT");
        assert_eq!(SURFACES[15].name, "GRASS");
        assert_eq!(get(8).skid, Some("SKID_DIRT"));
        assert_eq!(get(15).skid, Some("SKID_GRASS"));
        assert_eq!((get(8).circle, get(15).circle), (0.97, 0.96));
        assert_eq!(get(15).aero, 5.0);
        assert_eq!(get(ROAD).circle, 1.0);
        assert_eq!(get(0).name, "ROAD", "nothing under reads as road");
        assert_eq!(of_flags(0x1208), 8);
        assert_eq!(of_flags(0x0000), ROAD);
        assert_eq!(dominant(ROAD, 15), 15);
        assert_eq!(dominant(8, ROAD), 8);
        assert_eq!(aero_factor([15, 15, 1, 1], [true; 4]), 3.0);
        assert_eq!(aero_factor([15; 4], [false; 4]), 1.0);
        assert_eq!(ramp(12.5, (5.0, 20.0)), 0.5);
    }
}
