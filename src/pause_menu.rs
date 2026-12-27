//! The parts of the pause menu that are logic rather than drawing: the
//! pages and every setting (item 56), the scrolling window, and the teleport
//! table.
//!
//! Drawing stays in `main.rs`, which is where the font and the vita2d calls
//! are, and so do the actions that touch the world, the car and the GPU; but
//! the rest is ordinary data with edge cases, and `main.rs` compiles for no
//! host target so nothing in it can be tested. It lives here for that reason.

/// The first row a scrolling page should draw, keeping the selection in view
/// and the window full.
///
/// Four pages need it now. The lighting page's inline version was the only one
/// that had it right, and it hardcoded a window of six against a list of six,
/// where every case is degenerate.
pub fn menu_window_start(selected: usize, items: usize, rows: usize) -> usize {
    selected
        .saturating_sub(rows / 2)
        .min(items.saturating_sub(rows))
}

/// A step of the cursor over a grid of swatches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GridStep {
    Left,
    Right,
    Up,
    Down,
}

/// Where a grid's cursor goes, as the original's swatch grid moves it
/// (`0x522240` across, `0x522340` up and down; the paint screen's grid is 20
/// wide, `0x56AF..` sets `+0x178` to 0x14): LEFT and RIGHT wrap within the
/// row, the last row's first swatch going to the list's last; UP and DOWN
/// keep the column and wrap top to bottom, and do nothing on a single row.
pub fn grid_step(selected: usize, count: usize, columns: usize, step: GridStep) -> usize {
    if count == 0 || columns == 0 {
        return 0;
    }
    let i = selected.min(count - 1);
    match step {
        GridStep::Left if i % columns != 0 => i - 1,
        GridStep::Left if i == count - count % columns => count - 1,
        GridStep::Left => (i + columns - 1).min(count - 1),
        GridStep::Right if i == count - 1 => {
            if count % columns == 0 {
                count - columns
            } else {
                count - count % columns
            }
        }
        GridStep::Right if (i + 1) % columns != 0 => i + 1,
        GridStep::Right => i + 1 - columns,
        _ if columns >= count => i,
        GridStep::Up if i < columns => {
            let below = count - count % columns + i;
            if below >= count {
                below - columns
            } else {
                below
            }
        }
        GridStep::Up => i - columns,
        GridStep::Down if i + columns < count => i + columns,
        GridStep::Down => {
            let wrapped = i as isize + (count % columns) as isize - count as isize;
            (if wrapped < 0 {
                wrapped + columns as isize
            } else {
                wrapped
            }) as usize
        }
    }
}

/// A place worth driving to on purpose, and the record that has to be resident
/// before the car can be put there.
///
/// Every one is somewhere a runlog reported something, and every height is the
/// drive surface `deckprobe` measures at that XY rather than a guess. The car
/// is dropped a short way onto it, so a height that is slightly low still
/// lands rather than spawning inside the road.
pub struct TeleportTarget {
    pub name: &'static str,
    pub record: usize,
    pub x: f32,
    pub y: f32,
    /// The measured road or terrain height at `(x, y)`.
    pub ground: f32,
    /// Radians, so the car faces something useful on arrival.
    pub heading: f32,
}

/// How far above the measured surface to place the car.
pub const TELEPORT_DROP: f32 = 1.2;

/// The record numbers the streamer will accept, matching
/// `vita_residency::FIRST_PRIMARY_RECORD..=LAST_PRIMARY_RECORD`. Duplicated as
/// a plain range so the test below does not pull the streamer in.
const PRIMARY_RECORDS: std::ops::RangeInclusive<usize> = 26..=280;

/// Pruned after run 0042: the targets checked and
/// found fine there (items 10, 11, 12, 13, 21, 27, 28, 35 and 45) are gone,
/// and what is left is a few places worth starting from while developing.
pub const TELEPORTS: [TeleportTarget; 12] = [
    TeleportTarget {
        name: "P34 spawn (start)",
        record: 243,
        x: 663.6,
        y: -111.0,
        ground: 15.338,
        heading: -0.75,
    },
    // The street where run 0041's light marks were left, facing the wall
    // lights (`XO_LightWallA`) and the vista spotlights. Lane
    // `RDP_LANEB_WD_AA_KT` by `deckprobe ... at -321.7,-438.8`.
    TeleportTarget {
        name: "City lights, rec 195",
        record: 195,
        x: -321.7,
        y: -438.8,
        ground: 19.682,
        heading: 1.65,
    },
    // Run 0041's third mark, facing west down the street to the four
    // traffic lights 27 to 52 m off, whose flares blink, with the casino's
    // neon and its sign either side. Road `RDP_ROADSTRIP_COBBLESTO` by
    // `deckprobe ... at -471.8,-424.7`, nothing upright within 4 m.
    TeleportTarget {
        name: "Casino lights, rec 189",
        record: 189,
        x: -471.8,
        y: -424.7,
        ground: 21.517,
        heading: 3.14,
    },
    // Facing the elevated train line 53 m east (item 31), where the painted
    // cars run for 4.4 s and wait 10. Lane `RDP_LANEA_YS_AB_KT`, the record
    // by `deckprobe ... at 176,-900`, nothing upright within 4 m.
    TeleportTarget {
        name: "Trains, rec 211",
        record: 211,
        x: 176.0,
        y: -900.0,
        ground: 16.479,
        heading: 0.0,
    },
    // The foot of the hill road run 0038 juggled the car on (item 33),
    // facing up it: the climb runs through records 42 and 41 to z 172.
    TeleportTarget {
        name: "Item 33 hill, rec 43",
        record: 43,
        x: -2137.5,
        y: 1207.5,
        ground: 72.739,
        heading: 1.0,
    },
    // 60 m short of G37's parking ramp (item 44), on the line run 0041
    // took into it before three launches and a reset. Road
    // `RDP_ROADSTRIP_COBBLEROA` by `deckprobe ... at -442.4,-190.3`.
    TeleportTarget {
        name: "Item 44 ramp, rec 191",
        record: 191,
        x: -442.4,
        y: -190.3,
        ground: 27.093,
        heading: 1.0,
    },
    // 80 m east of the `XB_Shortcuttunnel` floor (item 44), facing it, on
    // the line runs 0039 and 0040 drove in. Lane `RDP_LANEC_NL_AA_KT` by
    // `deckprobe ... at -892.4,-1424.4`.
    TeleportTarget {
        name: "Item 44 tunnel, rec 139",
        record: 139,
        x: -892.4,
        y: -1424.4,
        ground: 18.375,
        heading: 3.0,
    },
    // The test list's places (2026-12-14), each by `deckprobe ... at x,y`:
    // record 136's dirt bank (Coal Harbour), 45 m east of the edge race
    // 4042 drives off, on run 0380's line west (surface `D300`), and on
    // the bank's top 5 m from its north-west edge, facing it (`5300`);
    // record 168's road 80 m short of record 170's crest, where run 0380's
    // two flips began, facing it (`4E00`).
    TeleportTarget {
        name: "Dirt bank, race line, rec 136",
        record: 136,
        x: -1100.0,
        y: -1393.0,
        ground: 13.934,
        heading: 3.0,
    },
    TeleportTarget {
        name: "Dirt bank, top, rec 136",
        record: 136,
        x: -1151.4,
        y: -1375.8,
        ground: 16.672,
        heading: -2.25,
    },
    TeleportTarget {
        name: "Hill crest, rec 168",
        record: 168,
        x: 540.0,
        y: -1833.0,
        ground: 18.570,
        heading: 0.38,
    },
    // Run 0060's first mark (item 98), beside City Hall: the 11 m sliver of
    // `TRN_UC_Terrain_CHOP_C14_R5` that smears `ARC_COURTGD_09`
    // (`uvprobe`) lies in a court the original's fences (`0x1614`) and
    // walls close on every side, its ground the only collision there
    // (item 187: the car teleported in at (-892.2, 623.6) was shut in). So
    // the road west of it, the route node N38's reset left the car on in
    // run 0182 ((325, 3)), facing the court: a place the PC can stand too.
    TeleportTarget {
        name: "Item 98 strip, rec 65",
        record: 65,
        x: -913.6,
        y: 631.0,
        ground: 31.590,
        heading: -0.33,
    },
    // The City Core car lot's door square (`CC_CAR_LOT_1`, the World Map's
    // travel there in run 0181), facing north-east to the skyline the
    // PC screenshots show (item 90's panoramas). The pavement east
    // of it, (-692, -876), is fenced in by the original (`0x1614` on every
    // side; item 187, run 0181's "am locked in").
    TeleportTarget {
        name: "Car lot skyline, rec 94",
        record: 94,
        x: -727.5,
        y: -876.5,
        ground: 17.810,
        heading: 1.03,
    },
];

impl TeleportTarget {
    /// Where the car should appear.
    pub fn spawn_height(&self) -> f32 {
        self.ground + TELEPORT_DROP
    }
}

// ---------------------------------------------------------------------------
// The settings and the pages (item 56)
//
// Every page is data: a list of entries, each a setting, a page to open or
// the exit. One handler moves the selection, adjusts, resets and goes back,
// and hands `main.rs` what happened; `main.rs` only draws the page and
// carries out what touches the world, the car or the GPU. Until 2026-09-25
// each of seven pages had its own input block and its own drawing block.
//
// Every setting has one default, and where it comes from: the original's
// own value (canon), a value picked on the device with no source found yet
// (authored), or a choice of this runtime's with no counterpart in the
// original (ours). A setting away from its default is marked in the menu
// and listed in the run log, so a forgotten slider is never mistaken for the
// game. `tools/research-map-cars-shops/PLAN.md` section 3 has the reasoning.
// ---------------------------------------------------------------------------

/// Where a setting's default comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// The original's own value, out of its data or its executable, or a
    /// multiplier on one at 1.00.
    Canon,
    /// Picked on the device where no source has been found; it gives way to
    /// the original's value when one is.
    Authored,
    /// This runtime's own choice or model parameter, with no counterpart in
    /// the original.
    Ours,
}

impl Source {
    pub fn label(self) -> &'static str {
        match self {
            Source::Canon => "canon",
            Source::Authored => "authored",
            Source::Ours => "ours",
        }
    }
}

/// How a slider moves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    /// By a fixed amount.
    Add(f32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Slider {
        min: f32,
        max: f32,
        step: Step,
        decimals: u8,
    },
    /// On is 1.0 and off 0.0.
    Toggle,
    /// One of a few named steps, held as 0 to `labels.len() - 1`.
    Choice { labels: &'static [&'static str] },
}

/// What the menu shows and logs for one setting, and its default.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spec {
    pub label: &'static str,
    /// Its name in the run log.
    pub log: &'static str,
    pub kind: Kind,
    /// The default, until [`Settings::adopt_default`] gives the car's own.
    pub default: f32,
    pub source: Source,
    /// One line on where the default comes from, shown for the selected row.
    pub note: &'static str,
}

const fn slider(min: f32, max: f32, step: f32) -> Kind {
    Kind::Slider {
        min,
        max,
        step: Step::Add(step),
        decimals: 2,
    }
}

/// A whole-number percentage, a point a press.
const fn percent(min: f32, max: f32) -> Kind {
    Kind::Slider {
        min,
        max,
        step: Step::Add(1.0),
        decimals: 0,
    }
}

/// The Weight Transfer row's values ([`Settings::weight_transfer`]).
pub const WEIGHT_TRANSFER_LABELS: [&str; 3] = ["On", "Off in Street X", "Off"];

const fn spec(
    label: &'static str,
    log: &'static str,
    kind: Kind,
    default: f32,
    source: Source,
    note: &'static str,
) -> Spec {
    Spec {
        label,
        log,
        kind,
        default,
        source,
        note,
    }
}

/// Every setting the menu holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    // Car > Handling: this runtime's model, per car.
    Steering,
    // Car > Lights: its own lamps.
    Headlights,
    RearLights,
    // Car > Look: how the car is lit.
    CarShadow,
    // World > Light.
    Emissive,
    LampGlow,
    // World > Streaming.
    CookOnDevice,
    LeanDraw,
    // Screen > Camera.
    FieldOfView,
    ViewDistance,
    // Options > Gameplay > Explore Map Mode.
    MapMode,
    // Sound.
    EngineVolume,
    // Controls: the stick's calibration (`vita_controls::StickResponse`).
    StickDeadZone,
    StickFineRange,
    StickFineOutput,
    // Options > Gameplay and Player.
    SpeedUnits,
    CareerDifficulty,
    CameraView,
    // The original's rows added 2026-09-26 (`tools/research-run44/MENUS.md`
    // 2.2 to 2.5): Gameplay > Save, Audio > Master Volume, Player >
    // Transmission and Gauges, Display > Car Headlight and Particle System.
    SaveMode,
    MasterVolume,
    Transmission,
    Gauges,
    CarHeadlight,
    ParticleSystem,
    // Developer > Streaming: free roam's traffic (item 84).
    Traffic,
    TrafficFlash,
    // Options > Audio, and Developer > Streaming: the car's and the world's
    // sounds (item 38).
    EffectsVolume,
    // Developer > Car look: the car's environment term (item 14).
    CarReflection,
    // Developer > Car look: its cube, per pixel (item 14, N23, `car_envmap`).
    CarReflectionCube,
    CarReflectionScenery,
    CarReflectionStrength,
    // Developer > Screen: vita2d's multisampling, at the next start (item 94).
    AntiAliasing,
    // Options > Display: the screen kept from dimming and the Vita from
    // sleeping on its own while the game plays (ours, `sleep_wake`).
    KeepAwake,
    // Developer > Sound Levels: each sound's level on the original's mix
    // (item 91).
    SoundGear,
    SoundTurbo,
    SoundSweetener,
    SoundNitrous,
    // Developer > World light: the wet road's reflection (item 57).
    RoadReflection,
    // Developer > Screen: the status lines' text (item 62).
    StatusLines,
    // Options > Display, and Developer > World light: the original's bloom
    // (item 57, `bloom`).
    OverBright,
    // Developer > Screen: the CPU's and the GPU's clocks (item 62).
    Clocks,
    // Options > Controls > Right Stick: the right stick's own calibration,
    // the left's three rows (ours).
    RightStickDeadZone,
    RightStickFineRange,
    RightStickFineOutput,
    // Developer > Screen: how long a shop's cursor rests before the car is
    // built with what it is on (ours).
    ShopPreviewDelay,
    // Developer > Car look: the skid marks' life (item 111, ours).
    SkidLife,
    // Developer > Sound Levels: the world's placed sounds (research note O3):
    // traffic's engines, and the fountains and the train.
    SoundTraffic,
    SoundWorld,
    // Options > Gameplay > Rearview Mirror (item 108).
    RearviewMirror,
    // Options > Gameplay > Jump Camera (item 56, research note N9).
    JumpCamera,
    // Options > Display: the original's "Rain Splatter" (`g_RainEnable`,
    // `0x870D10`): the drops on the lens.
    RainSplatter,
    RainFog,
    RainTint,
    // Developer > Sound Levels: the rain's loop (N7, `weather_sound`).
    SoundRain,
    // Developer > Streaming: the most opponents a career race loads and races
    // (item 160, `career_field`).
    CareerOpponents,
    // Options > Audio: the original's row 4 (item 170, the movies).
    SpeechVolume,
    // Developer > Streaming: the dyno as a scene in Region G (item 80, N8).
    DynoScene,
    // Options > Player: the original's "Score" (`OPT_PLAYER_SCORE`,
    // `0x83AA67`): the style feature's messages (N47, `car_style`).
    Score,
    // Developer > Streaming: where Start new career begins (item 70,
    // `career_start`).
    CareerStart,
    // Developer > Streaming: the scenery's high or normal meshes (N64).
    WorldDetail,
    // Developer > Camera: GXM's parameter buffer, at the next start, and
    // the GPU's time a scene (item 62, REPORT-gpu A1 and A2).
    ParameterBuffer,
    GpuTimer,
    // Developer > World light: Over Bright's display depth in CDRAM (item
    // 62, REPORT-gpu A5).
    OverBrightDepth,
    // Options > Display: the original's Motion Blur (N60's layer 1,
    // `screen_fx`).
    MotionBlur,
    // Options > Display: the original's Enhanced Contrast (N60's layer 3,
    // `screen_contrast`).
    EnhancedContrast,
    // Options > Display: the original's Depth Of Field (N86,
    // `depth_of_field`).
    DepthOfField,
    // Options > Audio: the soundtrack's two volumes and its order (item
    // 170, research note N63: the original's Menu Music, Game Music and the EA
    // Trax screen's Sequential or Random).
    MenuMusicVolume,
    GameMusicVolume,
    MusicOrder,
    // Options > Audio: the original's row 6, the skids' and the road's level
    // through the mix maps (N70, `0x83AA40`).
    TireVolume,
    // Options > Display: the original's Crowd (`g_CrowdEnable`, the race
    // intros' skinned actors, `nis_intro`).
    Crowd,
    // Developer > Handling model > Weight transfer: the tyres' force along
    // the car torques the body about its centre of gravity (`0x5B0520`,
    // `0x59BB00`), a launch squatting onto the rear, braking diving (item
    // 152, `vita_vehicle::canon_suspension`); off, no such pitch.
    WeightTransfer,
    // Developer > Handling model > Step per frame: the player's car stepped
    // once a drawn frame by the frame's own time, in steps of at most 1/120
    // (`0x57EAD0`, `0x609CE0`, `physics_step`); off, the fixed 1/120 steps
    // and their carried remainder.
    PhysicsPerFrame,
    // Developer > Handling model > Pad steering: the stick steers as the
    // original's pad and keyboard do (`0x416BB0`, `human_steering`); off,
    // the original's wheel (`0x4061C0`, `car_tyre::steering_angle`), the
    // port's stick until 2026-12-10.
    PadSteering,
    // Developer > Streaming: how many of free roam's racers load, 1 to 3
    // (ours, 2026-12-03: a developer setting to experiment with; the
    // original's three the default).
    FreeRoamRacerCount,
    // Developer > Streaming: traffic's moves on the spare cores
    // (`fork_join`; ours, the picture the same).
    TrafficOnSpareCores,
    // Developer > Streaming: the main thread's allocations sampled into the
    // run log (`alloc_sample`; ours, dev-only, item 201), Off.
    AllocSampler,
    // Options > Gameplay in the front end: the game's language (ours, the
    // PC's being its installer's; `language`).
    Language,
    // Options > Player: the profile's player block (`0x83AA64`, MENUS.md
    // 2.5): Stability Control (`+0x16`, `stability_control`), the race
    // HUD's four (`+0x01`, `+0x02`, `+0x14`, `+0x05`, `hud_options`) and
    // the main menu's Ask for Transmission (`+0x06`).
    StabilityControl,
    RacePosition,
    LapInfo,
    SplitTime,
    Leaderboard,
    AskForTransmission,
    // Options > Gameplay: Race Map Mode (`0x83AA1B`), the minimap in a race.
    RaceMapMode,
    // The main menu's Options > Audio: Audio Mode (`0x83AA50`).
    AudioMode,
    // Options > Player: Feedback (`0x83AA68`, the player block's `+0x04`),
    // the vibration (`pad_rumble`) on an external controller's motors.
    Feedback,
    // Developer > Handling model > Drawn walls: who meets the port's walls
    // from drawn structures (ours, encyclopedia 36.7; `drawn_walls`).
    DrawnWalls,
    // Developer > Streaming: LAN play's stage 0 test (item 203, ours,
    // dev-only, item 201): host a LAN server or join the first one found.
    LanTest,
    // LAN Main's Options > LAN Options (`0x4B81A0`): the names over the
    // cars in a LAN race (`0x8500C9`) and the lobby's warning at a join
    // (`0x8500CA`, `lan_screens::Front::lobby_input`).
    ShowPlayerNames,
    BadConnectionWarning,
    // Options > Display: Horizon Fog (`g_HorizonFogEnable`, `0x870D0C`;
    // `horizon_fog`).
    HorizonFog,
    // Options > Display: Light Trails (`0x870CE0`; `light_trails`).
    LightTrails,
}

pub const KEY_COUNT: usize = 93;

/// The LAN test row's values ([`Key::LanTest`]).
pub const LAN_TEST_LABELS: [&str; 4] = [
    "Off",
    "Host LAN server",
    "Join a LAN server",
    "Join an address",
];

/// The field of view's range in degrees: `main.rs`'s `CAMERA_FOV_MIN` and
/// `CAMERA_FOV_MAX`, 0.55 and 1.40 radians.
pub const FOV_RANGE_DEGREES: [f32; 2] = [31.5, 80.2];

impl Key {
    pub const ALL: [Key; KEY_COUNT] = [
        Key::Steering,
        Key::Headlights,
        Key::RearLights,
        Key::CarShadow,
        Key::Emissive,
        Key::LampGlow,
        Key::CookOnDevice,
        Key::LeanDraw,
        Key::FieldOfView,
        Key::ViewDistance,
        Key::MapMode,
        Key::EngineVolume,
        Key::StickDeadZone,
        Key::StickFineRange,
        Key::StickFineOutput,
        Key::SpeedUnits,
        Key::CareerDifficulty,
        Key::CameraView,
        Key::SaveMode,
        Key::MasterVolume,
        Key::Transmission,
        Key::Gauges,
        Key::CarHeadlight,
        Key::ParticleSystem,
        Key::Traffic,
        Key::TrafficFlash,
        Key::EffectsVolume,
        Key::CarReflection,
        Key::CarReflectionCube,
        Key::CarReflectionScenery,
        Key::CarReflectionStrength,
        Key::AntiAliasing,
        Key::KeepAwake,
        Key::SoundGear,
        Key::SoundTurbo,
        Key::SoundSweetener,
        Key::SoundNitrous,
        Key::RoadReflection,
        Key::StatusLines,
        Key::OverBright,
        Key::Clocks,
        Key::RightStickDeadZone,
        Key::RightStickFineRange,
        Key::RightStickFineOutput,
        Key::ShopPreviewDelay,
        Key::SkidLife,
        Key::SoundTraffic,
        Key::SoundWorld,
        Key::RearviewMirror,
        Key::JumpCamera,
        Key::RainSplatter,
        Key::RainFog,
        Key::RainTint,
        Key::SoundRain,
        Key::CareerOpponents,
        Key::SpeechVolume,
        Key::DynoScene,
        Key::Score,
        Key::CareerStart,
        Key::WorldDetail,
        Key::ParameterBuffer,
        Key::GpuTimer,
        Key::OverBrightDepth,
        Key::MotionBlur,
        Key::EnhancedContrast,
        Key::DepthOfField,
        Key::MenuMusicVolume,
        Key::GameMusicVolume,
        Key::MusicOrder,
        Key::TireVolume,
        Key::Crowd,
        Key::WeightTransfer,
        Key::PhysicsPerFrame,
        Key::PadSteering,
        Key::FreeRoamRacerCount,
        Key::TrafficOnSpareCores,
        Key::AllocSampler,
        Key::Language,
        Key::StabilityControl,
        Key::RacePosition,
        Key::LapInfo,
        Key::SplitTime,
        Key::Leaderboard,
        Key::AskForTransmission,
        Key::RaceMapMode,
        Key::AudioMode,
        Key::Feedback,
        Key::DrawnWalls,
        Key::LanTest,
        Key::ShowPlayerNames,
        Key::BadConnectionWarning,
        Key::HorizonFog,
        Key::LightTrails,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    /// The original's option rows of more than one value, which step round
    /// at their ends ([`Settings::adjust`]); every other row stops.
    pub fn wraps(self) -> bool {
        matches!(
            self,
            Key::CareerDifficulty
                | Key::MapMode
                | Key::RaceMapMode
                | Key::SaveMode
                | Key::SpeedUnits
                | Key::Transmission
                | Key::StabilityControl
                | Key::CameraView
                | Key::SplitTime
                | Key::AudioMode
        )
    }

    pub fn spec(self) -> Spec {
        use Source::{Authored, Canon, Ours};
        const HANDLING: &str = "This runtime's tyre model, not the original's";
        match self {
            Key::Steering => spec(
                "Steering sensitivity",
                "steer",
                slider(0.25, 2.00, 0.05),
                1.0,
                Ours,
                "The pad's steering response",
            ),
            Key::Headlights => spec(
                "Headlight lens glow",
                "head",
                slider(0.00, 2.00, 0.05),
                0.0,
                Ours,
                "Ours, off by default: the original lights lamps by flares alone",
            ),
            Key::RearLights => spec(
                "Rear lens glow",
                "rear",
                slider(0.00, 2.00, 0.05),
                0.0,
                Ours,
                "Ours, off by default: the original lights lamps by flares alone",
            ),
            Key::CarShadow => spec(
                "Car Shadow / Neon",
                "shadow",
                slider(0.00, 1.00, 0.10),
                1.0,
                Canon,
                "A share of the original's shadow",
            ),
            Key::Emissive => spec(
                "Emissive glow",
                "emissive",
                slider(0.00, 2.00, 0.05),
                1.0,
                Canon,
                "1.00: the glow materials as the world shader draws them",
            ),
            Key::LampGlow => spec(
                "Light Glow",
                "glow",
                slider(0.00, 2.00, 0.10),
                1.0,
                Canon,
                "The coronas' alpha, 0x7F3CC8",
            ),
            Key::CookOnDevice => spec(
                "Cook records on device",
                "cook",
                Kind::Toggle,
                1.0,
                Ours,
                "A record missing from the card is cooked here",
            ),
            Key::LeanDraw => spec(
                "Lean draw state",
                "lean",
                Kind::Toggle,
                0.0,
                Ours,
                "World draws skip state they repeat (item 62)",
            ),
            Key::FieldOfView => spec(
                "Field of view",
                "fov",
                Kind::Slider {
                    min: FOV_RANGE_DEGREES[0],
                    max: FOV_RANGE_DEGREES[1],
                    step: Step::Add(2.0),
                    decimals: 1,
                },
                63.2,
                Canon,
                "Degrees, vertical: the original's chase angle, 71.52 stored (0x7EB5B4, drawn 1.1 wide by 0x5C7EC0), its 4:3 width kept at 960x544 (Hor+, tools/research-fov); the port ran 64.4 before",
            ),
            Key::ViewDistance => spec(
                "View distance",
                "view",
                Kind::Slider {
                    min: 150.0,
                    max: 450.0,
                    step: Step::Add(15.0),
                    decimals: 0,
                },
                300.0,
                Ours,
                "Metres; render_ms in the log prices it",
            ),
            Key::MapMode => spec(
                "Explore Map Mode",
                "map_mode",
                Kind::Choice {
                    labels: &["Off", "Static", "Rotate"],
                },
                2.0,
                Canon,
                "The minimap (item 53), 0x83AA1C: Rotate turns it with the car",
            ),
            Key::EngineVolume => spec(
                "Engine Volume",
                "engine_volume",
                Kind::Slider {
                    min: 0.0,
                    max: 100.0,
                    step: Step::Add(5.0),
                    decimals: 0,
                },
                100.0,
                Canon,
                "OPT_AUDIO_ENGINE_VOL, 1.0 (0x49A900, 0x83AA3C): the engine, its gear changes, turbo and spark chatter through the mix maps' MasterVol (N70, N35)",
            ),
            Key::MenuMusicVolume => spec(
                "Menu Music Volume",
                "menu_music_volume",
                Kind::Slider {
                    min: 0.0,
                    max: 100.0,
                    step: Step::Add(5.0),
                    decimals: 0,
                },
                70.0,
                Canon,
                "OPT_AUDIO_MENU_MUSIC_VOL, 0.7 (0x51172A): the front end's songs and ambience through the mix maps' Music channel 0 (N63c)",
            ),
            Key::GameMusicVolume => spec(
                "Game Music Volume",
                "game_music_volume",
                Kind::Slider {
                    min: 0.0,
                    max: 100.0,
                    step: Step::Add(5.0),
                    decimals: 0,
                },
                100.0,
                Canon,
                "OPT_AUDIO_GAME_MUSIC_VOL, 1.0 (0x511731): the game's songs and ambience through Music channel 1 (N63c); at 0 the regional ambience plays instead",
            ),
            Key::MusicOrder => spec(
                "EA Trax Order",
                "music_order",
                Kind::Choice {
                    labels: &["Sequential", "Random"],
                },
                1.0,
                Canon,
                "The EA Trax screen's shuffle (0x83AA58), Random by default (0x51174C): Random draws each song once a round",
            ),
            Key::AllocSampler => spec(
                "Allocation sampler",
                "alloc_sampler",
                Kind::Toggle,
                0.0,
                Ours,
                "Developer only: one in 7919 of the main thread's allocations has its stack copied, and the run log gets them as alloc_sample lines every 120 frames, for tools/research-speed/alloc_sites.py to name their sites against the .elf. Off by default; it costs a little time only while on",
            ),
            Key::TrafficOnSpareCores => spec(
                "Traffic on spare cores",
                "traffic_spare_cores",
                Kind::Toggle,
                1.0,
                Ours,
                "Traffic's cars' moves and their stand on the ground, and the racers' steps, run on cores 1 and 2 beside the main thread, traffic's thinks and the intersections still in order on it, so the picture is the same; the run log's traffic_cost line says what it costs and how many moves the helpers took. Off: all on the main thread",
            ),
            Key::Language => spec(
                "Language",
                "language",
                Kind::Choice {
                    labels: &crate::language::OFFERED_NAMES,
                },
                crate::language::system().choice().unwrap_or(0) as f32,
                Ours,
                "The game's text, fonts and credits, LANGUAGES/<language>.bin, as the original's switch loads them (0x512360); the languages whose files hold text. The PC takes its language from its installer and has no such row; the default is the Vita's own language, English where the game has none for it, until the first start's question records a choice",
            ),
            Key::Feedback => spec(
                "Feedback:",
                "feedback",
                Kind::Toggle,
                1.0,
                Canon,
                "MU_PAUSE_VIBRATION_PC, +0x04, On: the vibration as the original mixes it (0x5727B0, 0x572610: hits, bottoming out, slides, engine heat, the countdown's revs, nitrous), on a paired controller's motors (pad_rumble); the handheld has none",
            ),
            Key::StabilityControl => spec(
                "Stability Control",
                "stability_control",
                Kind::Choice {
                    labels: &["On", "Off"],
                },
                1.0,
                Canon,
                "OPT_PLAYER_HANDLING, +0x16, Off on a new profile (0x5025B0); the car at once and every racer at a race's start (0x403C20). On: 0.85 of the grip outside a drift, the rear stability, the 17 kN m yaw clamp and the handbrake's half from 0.2; Off: the whole grip but the rear's below 50 mph, the rear stability only two seconds after another car's hit, no yaw clamp but against a slide, the handbrake's half only sliding under 80 mph (stability_control)",
            ),
            Key::RacePosition => spec(
                "Race Position",
                "race_position",
                Kind::Toggle,
                1.0,
                Canon,
                "OPT_PLAYER_POSITION, +0x01, On: the race HUD's place and racers (0x5F33B0's feature 0x200)",
            ),
            Key::LapInfo => spec(
                "Lap Info",
                "lap_info",
                Kind::Toggle,
                1.0,
                Canon,
                "OPT_PLAYER_LAP_INFO, +0x02, On: the lap count, the lap's time and a finished lap's time (feature 0x508); the timing runs on either way",
            ),
            Key::SplitTime => spec(
                "Split Time",
                "split_time",
                Kind::Choice {
                    labels: &["Leader", "Lap Record", "Best Lap", "Last Lap", "Off"],
                },
                0.0,
                Canon,
                "OPT_PLAYER_SPLIT_TIME_TYPE, +0x14, Leader: the notice at a split or a lap's end (0x4DA090); Leader the gap to the leader (to second when leading), Lap Record and Best Lap the lap's time, Last Lap the lap against the one before; Off none (feature 0x80)",
            ),
            Key::Leaderboard => spec(
                "Leaderboard",
                "leaderboard",
                Kind::Toggle,
                1.0,
                Canon,
                "OPT_GAMEPLAY_LEADERBOARD, +0x05, On: the race HUD's board of names and gaps (feature 0x800000)",
            ),
            Key::AskForTransmission => spec(
                "Ask for Transmission",
                "ask_transmission",
                Kind::Toggle,
                1.0,
                Canon,
                "OPT_PLAYER_PROMPT_FOR_TRANNY, +0x06, On: Quick Race's Accept asks Manual or Auto before any race but a drag (0x4FC1F0); Off: the race starts on the Transmission row's",
            ),
            Key::RaceMapMode => spec(
                "Race Map Mode",
                "race_map_mode",
                Kind::Choice {
                    labels: &["Off", "Static", "Rotate"],
                },
                2.0,
                Canon,
                "OPT_GAMEPLAY_RACING_MINIMAP, 0x83AA1B, Rotate: the minimap in a race or an outrun, as Explore Map Mode is free roam's and a Free Run's (0x5EA8E0, 0x4CA840: the race kind 0x89E7B0 not 0)",
            ),
            Key::AudioMode => spec(
                "Audio Mode",
                "audio_mode",
                Kind::Choice {
                    labels: &["Mono", "Stereo"],
                },
                1.0,
                Canon,
                "OPT_AUDIO_MODE, 0x83AA50, Stereo (0x5116E0): Mono sends each channel's half of both to both, the game's and the movies' sound alike (0x721681's output 1)",
            ),
            Key::FreeRoamRacerCount => spec(
                "Free roam racer count",
                "free_roam_racer_count",
                Kind::Slider {
                    min: 1.0,
                    max: 3.0,
                    step: Step::Add(1.0),
                    decimals: 0,
                },
                3.0,
                Ours,
                "How many of the career's free roam's ambient racers load (0x53F000, whom an outrun challenges): the original's three, or fewer to weigh the frame rate (each costs about 2 to 5 ms a frame); an outrun challenges the ones there are; from the next start",
            ),
            Key::SpeechVolume => spec(
                "Speech & Movie Volume",
                "speech_volume",
                Kind::Slider {
                    min: 0.0,
                    max: 100.0,
                    step: Step::Add(5.0),
                    decimals: 0,
                },
                100.0,
                Canon,
                "OPT_AUDIO_SPEECH_VOL, 1.0 (0x5116E0, 0x83AA2C): a movie's level is its own byte times Master Volume times this (0x525E10)",
            ),
            Key::DynoScene => spec(
                "Dyno scene",
                "dyno_scene",
                Kind::Toggle,
                0.0,
                Canon,
                "The dyno as the original shows it (item 80, N8): Performance Tuning / Dyno starts the runtime again in Region G, DynoEnter brings the car in, the pages stand over it, Dyno Run holds it on four rollers and revs it through the gears under the dyno's own camera (the sticks turn it, L and R zoom) with the chart following the revs, and Quit Tuning plays DynoExit; off, the pages in the shop and the chart on a timer as before. Off until it has been driven; from the next entry",
            ),
            Key::WorldDetail => spec(
                "World Detail",
                "world_detail",
                Kind::Toggle,
                1.0,
                Canon,
                "Options > Display, the PC's World Detail (0x870CF4). On: each scenery instance's high mesh (0x34102 +0x20), as the original's World Detail 2 and 3 draw where the projected size scores high; off: its normal mesh (+0x24), as World Detail 0 and 1 draw, Bayview's drawn instances 0.646 of the triangles and 0.693 of the vertices (N64, scenerylod); a prop and a running part keep their high mesh, collision is the high mesh's either way; not the original's: one or the other everywhere, not chosen per instance by its projected size (O6)",
            ),
            Key::ParameterBuffer => spec(
                "Parameter buffer",
                "param_buffer",
                Kind::Choice {
                    labels: &["16 MiB", "32 MiB"],
                },
                1.0,
                Ours,
                "GXM's buffer of the scene's transformed geometry, from the next start: one too small for a dense view at 4x renders the scene in parts, storing and reloading colour and depth (REPORT-gpu 1.5); 16 MiB is GXM's default, 32 MiB comes out of the textures' heap",
            ),
            Key::GpuTimer => spec(
                "GPU timer",
                "gpu_timer",
                Kind::Toggle,
                1.0,
                Ours,
                "Each scene's GPU time from its fragment notification, logged every 120 frames as gpu_scenes (REPORT-gpu A1); off passes no notification",
            ),
            Key::OverBrightDepth => spec(
                "Over Bright depth in CDRAM",
                "bloom_depth",
                Kind::Toggle,
                1.0,
                Ours,
                "The display's depth in CDRAM (not the original's) for every display scene: Over Bright's break stores the world's depth and loads it again, 8.4 MB each way at 4x, which vita2d's depth takes over the memory bus from uncached main memory (REPORT-gpu A5a); off, vita2d's. Identical picture; made at the start before the textures' heap, display_depth in the log",
            ),
            Key::MotionBlur => spec(
                "Motion Blur",
                "motion_blur",
                Kind::Toggle,
                0.0,
                Canon,
                "g_MotionBlurEnable (0x870CDC): the frame drawn again over itself, stretched four times along the view's motion, past 90 km/h and harder with the nitrous (0x5CC460, N60's layer 1). The PC's default is On on its top three hardware tiers and Off on the lower ones. Needs the runtime's own programs",
            ),
            Key::EnhancedContrast => spec(
                "Enhanced Contrast",
                "enhanced_contrast",
                Kind::Toggle,
                0.0,
                Canon,
                "g_EnhancedContrast (0x870D00): the frame through the original's screen filter (0x5C68D0, N60's layer 3), each channel through a contrast curve, the tint of the place the camera is in added and the colour drawn towards a luminance curve, by the zones' tables in the region's bundle (N89, Sunrise Screen Tint). The PC's default is On on its top two hardware tiers and Off on the lower ones. Needs the runtime's own programs",
            ),
            Key::Crowd => spec(
                "Crowds",
                "crowd",
                Kind::Toggle,
                1.0,
                Canon,
                "g_CrowdEnable (0x870CD0): the race intros' crowd and flag girls, the skinned actors (0x61D150 draws none with it off, 0x61D1C1); Off, an offline race asks for no intro at all (0x5BF6D0 in 0x436840); the PC's default is On above its lowest preset (0x5BE870)",
            ),
            Key::DepthOfField => spec(
                "Depth Of Field",
                "depth_of_field",
                Kind::Toggle,
                1.0,
                Canon,
                "g_DepthOfFieldEnable (0x870CF0): where an intro's camera keys a focus (0x5D2982), the frame blurred beyond and before it by each pixel's depth (0x5CCCD0, N86); the chase, in-car and Jump cameras never ask for it. The PC's default is On on its top three hardware tiers and Off on the lower ones. Needs the runtime's own programs",
            ),
            Key::RainSplatter => spec(
                "Rain Splatter",
                "rain_splatter",
                Kind::Toggle,
                1.0,
                Canon,
                "g_RainEnable (0x870D10): twenty small lenses on the screen while it rains, over a copy of the frame (0x5C7AB0); the original's default is On above its preset 3 (0x5BE870)",
            ),
            Key::RainFog => spec(
                "Rain Fog",
                "rain_fog",
                Kind::Choice {
                    labels: &["Off", "Rain", "Always"],
                },
                1.0,
                Ours,
                "The regional fog (0x614300) as depth layers over the scene: the rain's fog while it rains, or the original's fog always (its normal and night resources), which it draws in every frame",
            ),
            Key::RainTint => spec(
                "Tinting",
                "rain_tint",
                Kind::Toggle,
                1.0,
                Canon,
                "Options > Display, the PC's Tinting (option 0x870D04): the screen's multiply by the weather's colour at the rain's intensity (0x5C7860), half grey doubled when dry, the fog's colour over 128 in full rain",
            ),
            Key::CareerStart => spec(
                "New career at",
                "career_start",
                Kind::Choice {
                    labels: &crate::career_start::LABELS,
                },
                0.0,
                Ours,
                "Where Start new career begins: D-Day, a new game (Scene01, the lent 350Z, the first car from the lot); or the start of stage 1 to 5, or stage 5 before the final race, as if what came before had been played: its races, shoots and covers done, a sponsor each stage, the bank they paid, one stock car (the one in use)",
            ),
            Key::StickDeadZone => spec(
                "Stick dead zone, %",
                "stick_dead",
                percent(0.0, 40.0),
                19.0,
                Ours,
                "Stick travel that does nothing; 19 is the runtime's 24 of 127",
            ),
            Key::StickFineRange => spec(
                "Fine range, % of travel",
                "stick_fine",
                percent(0.0, 100.0),
                0.0,
                Ours,
                "The start of the travel that steers only a little; 0 is none, 100 the whole travel",
            ),
            Key::StickFineOutput => spec(
                "Fine range steers, %",
                "stick_fine_out",
                percent(0.0, 100.0),
                5.0,
                Ours,
                "How far the stick steers at the end of the fine range",
            ),
            Key::RightStickDeadZone => spec(
                "Right stick dead zone, %",
                "right_stick_dead",
                percent(0.0, 40.0),
                19.0,
                Ours,
                "Right stick travel that does nothing; 19 is the runtime's 24 of 127",
            ),
            Key::RightStickFineRange => spec(
                "Fine range, % of travel",
                "right_stick_fine",
                percent(0.0, 100.0),
                0.0,
                Ours,
                "The start of the right stick's travel that turns the view only a little; 0 is none",
            ),
            Key::RightStickFineOutput => spec(
                "Fine range turns, %",
                "right_stick_fine_out",
                percent(0.0, 100.0),
                5.0,
                Ours,
                "How far the right stick turns the view at the end of the fine range",
            ),
            Key::WeightTransfer => spec(
                "Weight Transfer",
                "weight_transfer_mode",
                Kind::Choice {
                    labels: &WEIGHT_TRANSFER_LABELS,
                },
                1.0,
                Ours,
                "The tyres' forces leaning the body, as the original's every race (0x5B0520, 0x59BB00; item 152): a launch squats the car and loads its rear, braking dives it and loads the front, a corner rolls it onto its outside wheels. On, everywhere, the original's; Off in Street X, everywhere but Street X's races and test runs, whose tight corners drive steadier without it (the Author, run 0388); Off, nowhere, the body leaned by the springs and the aero alone",
            ),
            Key::PhysicsPerFrame => spec(
                "Step per frame",
                "physics_per_frame",
                Kind::Toggle,
                1.0,
                Canon,
                "The player's car stepped as the original steps it: once each drawn frame by that frame's own time (0x57EAD0, 0x609CE0), in k equal steps of at most 1/120 s, so every frame moves the car by exactly its own time and nothing is carried to the next; the tyres keep their substeps of at most 4.4 ms (0x5B72D0). Smoother motion, most of all in the Jump Camera's slow motion; the handling is unchanged. Off, fixed 1/120 s steps with the remainder carried, 2 to 6 a frame (item 152)",
            ),
            Key::DrawnWalls => spec(
                "Drawn walls",
                "drawn_walls",
                Kind::Choice {
                    labels: &crate::drawn_walls::DrawnWalls::LABELS,
                },
                2.0,
                Ours,
                "Developer only, a comparison: who meets the walls this runtime builds from the drawn buildings, rails and props the original's polygons do not cover (encyclopedia 36.7), which the original's cars never meet. No one (the default since 2026-12-11, the Author's ruling of 2026-12-10): every car meets the original's polygons alone, its fences among them, and a car driven off every polygon is reset as the original resets it (0x604740). Racers only: the racers meet them too, the default of 2026-12-10 while the racers' lines ran wide (item 180). Everyone: every car meets them, as before 2026-12-10",
            ),
            Key::ShowPlayerNames => spec(
                "Show Player Names",
                "show_player_names",
                Kind::Toggle,
                1.0,
                Canon,
                "OPT_ONLINE_SHOW_NAMES, 0x8500C9, On (0x5030E0): each other player's name over their car in a LAN race (0x4EBEC0)",
            ),
            Key::BadConnectionWarning => spec(
                "Bad Game Connection Warning",
                "bad_connection_warning",
                Kind::Toggle,
                1.0,
                Canon,
                "OL_OP_BADCONWARNING, 0x8500CA, On (0x5030E0): Join Game asks first where the round trip is over 175 ms or not yet known (0x4F1620)",
            ),
            Key::LanTest => spec(
                "LAN test",
                "lan_test",
                Kind::Choice {
                    labels: &LAN_TEST_LABELS,
                },
                0.0,
                Ours,
                "Developer only (item 203, stage 0): the network's first test, no screens yet. Host LAN server answers the server list's broadcast on UDP 9999 and takes joiners on UDP 9900, relaying their cars; Join a LAN server asks the network every 3 s and joins the first server that answers; Join an address asks for a server's address on the keyboard (ip or ip:port, kept for next time; step off and back to type another) and joins it, over the internet too where its port is forwarded. While a session runs this box shows the console's address and the session's state; the run log's lan lines carry the players, each link's round trip and loss and the cars heard; netpeer on a PC is the other side (nfsu2-vita/netpeer). Off closes the session",
            ),
            Key::HorizonFog => spec(
                "Horizon Fog",
                "horizon_fog",
                Kind::Toggle,
                1.0,
                Canon,
                "g_HorizonFogEnable (0x870D0C): the coloured glow of the city in the night sky (0x5C7470), a grid over the screen behind everything within some 350 m, its colours the eight glow sources of the region's bundle (0x34250); Bayview and the organic drags have them. The PC's default is On on its top three hardware tiers and Off on the lower ones",
            ),
            // Off until a run has timed it (ours): the frames first.
            Key::LightTrails => spec(
                "Light Trails",
                "light_trails",
                Kind::Toggle,
                0.0,
                Canon,
                "0x870CE0: the lamps' coronas drawn into a target that keeps a share of what was in it (0x5CBB00), so a lamp that moves on the screen leaves a trail, the blue longest; with Light Glow (0x5CB565). The target is Over Bright's, half the frame's size, and the fade by the clock at the original's 60 frames a second. The PC's default is On on its top three hardware tiers and Off on the lower ones. Needs the runtime's own programs",
            ),
            Key::PadSteering => spec(
                "Pad steering",
                "pad_steering",
                Kind::Toggle,
                1.0,
                Canon,
                "The stick steers as the original steers a pad or the keyboard (0x416BB0; 0x4061C0 only for a driving wheel): the wheels turn toward the stick's lock at a rate, about 0.1 s to full lock at rest and slower at speed; the lock falls with speed, grows as the stick is held, and the gas narrows it; into a slide the stick steers by the slip; just after a hit (a car, a prop, a barrier or a solid wall) the lock is a fifth, back over 0.7 s. Off, the wheel's steering, the stick's angle at once, as the port steered before 2026-12-10",
            ),
            Key::CareerDifficulty => spec(
                "Career Difficulty",
                "career_difficulty",
                Kind::Choice {
                    labels: &["Easy", "Medium", "Hard"],
                },
                1.0,
                Canon,
                "0x83AC30, the profile's +0x250, Medium on a new profile (0x515B15, the profile reset 0x515AA0 by 0x5346F0); LEFT and RIGHT wrap (0x49AF20): a career race's and free roam's racers' difficulty, 0x89E7F4 (0x5322E0, 0x5404A0)",
            ),
            Key::SpeedUnits => spec(
                "Speedometer Units",
                "units",
                Kind::Choice {
                    labels: &["MPH", "KM/H"],
                },
                if crate::language::current().kmh() {
                    1.0
                } else {
                    0.0
                },
                Canon,
                "0x83AA1A: MPH in English, KM/H in every other language, set again by a change of language (0x512360)",
            ),
            Key::CameraView => spec(
                "Camera",
                "drive_camera",
                Kind::Choice {
                    labels: &CAMERA_LABELS,
                },
                CAMERA_FAR,
                Canon,
                "OPT_PLAYER_DRIVE_CAMERA, +0x10, Far (0x5025B0): the original's Bumper, Hood, Close, Far and, in a drift race's pause alone, Super Far (0x502540), wrapping; Swivel is not the original's, the one free camera, where the original wraps back to Bumper",
            ),
            Key::SaveMode => spec(
                "Save",
                "save",
                Kind::Choice {
                    labels: &["Autosave", "Prompt", "Off"],
                },
                0.0,
                Authored,
                "0x844AD8/9; a new profile's is Prompt (0x5346F0: 0x515AA0); ours Autosave",
            ),
            Key::MasterVolume => spec(
                "Master Volume",
                "master_volume",
                Kind::Slider {
                    min: 0.0,
                    max: 100.0,
                    step: Step::Add(5.0),
                    decimals: 0,
                },
                100.0,
                Canon,
                "OPT_AUDIO_MASTER_VOL, 1.0 (0x49A720, 0x83AA28): every sound, through the mix maps' MasterVol on its curve (0.5 is about a third)",
            ),
            Key::Transmission => spec(
                "Transmission",
                "transmission",
                Kind::Choice {
                    labels: &["Auto", "Manual"],
                },
                0.0,
                Canon,
                "+0x15, Auto; Manual changes on Shift Up and Shift Down",
            ),
            Key::Gauges => spec(
                "Gauges",
                "gauges",
                Kind::Toggle,
                1.0,
                Canon,
                "+0x00, On: the speed, the gear and the revs",
            ),
            Key::Score => spec(
                "Score",
                "score",
                Kind::Toggle,
                1.0,
                Canon,
                "+0x03, On: a style moment's points and name at the right as it banks (power slides, hang time, a 360, a J-turn, a traffic hit's loss; 0x5EA8C0's feature 0x20000, 0x4DA710); off, none queued. The nitrous they earn is not this setting's",
            ),
            Key::CarHeadlight => spec(
                "Car Headlight",
                "car_headlight",
                Kind::Toggle,
                1.0,
                Canon,
                "g_CarHeadlightEnable (0x870CC4): the headlamps' light on the road",
            ),
            Key::ParticleSystem => spec(
                "Particle System",
                "particles",
                Kind::Toggle,
                1.0,
                Canon,
                "g_ParticleSystemEnable (0x870CEC): births of the effects whose +0x21 is 0, the smoke and the car's",
            ),
            Key::SoundGear => spec(
                "Gear Change",
                "sound_gear",
                percent(0.0, 200.0),
                100.0,
                Ours,
                "On the original's own mix, which is 100 (item 91)",
            ),
            Key::SoundTurbo => spec(
                "Turbo",
                "sound_turbo",
                percent(0.0, 200.0),
                100.0,
                Ours,
                "On the original's own mix, which is 100 (item 91)",
            ),
            Key::SoundSweetener => spec(
                "Engine Sweetener",
                "sound_sweetener",
                percent(0.0, 200.0),
                100.0,
                Ours,
                "On the original's own mix, which is 100 (item 91)",
            ),
            Key::SoundNitrous => spec(
                "Nitrous",
                "sound_nitrous",
                percent(0.0, 200.0),
                100.0,
                Ours,
                "On the original's own mix, which is 100 (item 91)",
            ),
            Key::SoundTraffic => spec(
                "Traffic",
                "sound_traffic",
                percent(0.0, 200.0),
                100.0,
                Ours,
                "Traffic's engines, on the original's own mix, which is 100",
            ),
            Key::SoundWorld => spec(
                "World",
                "sound_world",
                percent(0.0, 200.0),
                100.0,
                Ours,
                "The fountains and the train, on the original's own mix, which is 100",
            ),
            Key::SoundRain => spec(
                "Rain",
                "sound_rain",
                percent(0.0, 200.0),
                100.0,
                Ours,
                "The rain's loop (FX_Weather), on the original's own mix, which is 100",
            ),
            Key::AntiAliasing => spec(
                "Full Screen Anti-Aliasing",
                "msaa",
                Kind::Choice {
                    labels: &["Off", "2x", "4x"],
                },
                1.0,
                Ours,
                "vita2d's multisampling, from the next start: 2x takes 4 MiB, 4x 12 MiB",
            ),
            Key::KeepAwake => spec(
                "Keep Screen Awake",
                "keep_awake",
                Kind::Toggle,
                1.0,
                Ours,
                "While the game plays (the city, a race, a movie, a load) the screen does not dim and the Vita does not sleep on its own; the menus and the pause menu keep the system's timers",
            ),
            Key::StatusLines => spec(
                "Status lines",
                "status_lines",
                Kind::Choice {
                    labels: &["FPS only", "Full"],
                },
                0.0,
                Ours,
                "The top lines' text, a vita2d draw a letter: FPS only, the default, keeps the frame rate; the original draws no counter",
            ),
            Key::Clocks => spec(
                "Clock speed",
                "clocks",
                Kind::Choice {
                    labels: &["System", "Dynamic", "Highest"],
                },
                2.0,
                Ours,
                "System: the clocks the Vita starts the game at; Dynamic: raised while under 30 fps, eased over 45; Highest (the default, 2026-12-09): 444 MHz CPU, 222 GPU and bus, 166 crossbar, put back after the Vita wakes from sleep",
            ),
            Key::RearviewMirror => spec(
                "Rearview Mirror",
                "rearview_mirror",
                Kind::Toggle,
                1.0,
                Canon,
                "OPT_GAMEPLAY_REARVIEW (0x83AA18), On by default (0x511703): the mirror in the Bumper and Hood views (0x600090, 0x445A90; item 108)",
            ),
            Key::JumpCamera => spec(
                "Jump Camera",
                "jump_camera",
                Kind::Toggle,
                1.0,
                Canon,
                "OPT_GAMEPLAY_JUMP_CAMS (0x83AA20), On by default (0x5025B0): a camera beside the road for a predicted jump, the game slowed to 0.4 for up to 8 seconds, back to the chase on landing (item 56, research note N9)",
            ),
            Key::OverBright => spec(
                "Over Bright",
                "over_bright",
                Kind::Toggle,
                1.0,
                Canon,
                "g_OverBrightEnable (0x870CFC): the glow over what is bright, 0x5CCA00 (item 57)",
            ),
            Key::RoadReflection => spec(
                "Road Reflection",
                "road_reflection",
                Kind::Toggle,
                1.0,
                Canon,
                "g_RoadReflectionEnable (0x870CD4): every lamp's corona again under its ground, at the road's reflectivity (item 57), stretched upward 1.2 times dry to 10 in the rain's wet fade (0x490920 mode 2)",
            ),
            Key::CarReflection => spec(
                "Car Reflection",
                "car_reflection",
                Kind::Toggle,
                1.0,
                Canon,
                "g_CarEnvironmentMapEnable (0x870CB8): the car reflects its cube, or the sky per vertex (item 14)",
            ),
            Key::CarReflectionCube => spec(
                "Car reflection cube",
                "car_reflection_cube",
                Kind::Choice {
                    labels: &["Per vertex", "Low", "Medium", "High"],
                },
                1.0,
                Canon,
                "The cube around the car, looked up per pixel (IDI_CAR_FX; 0x5CAAD0, 0x5C3450): Low redraws one face a frame (the original's lowest, 0x5BE870), Medium three, High all six; Per vertex is not the original's (v71): the sky taken at each vertex. Needs the runtime's own programs",
            ),
            Key::CarReflectionScenery => spec(
                "Car reflection scenery",
                "car_reflection_scenery",
                Kind::Toggle,
                1.0,
                Canon,
                "g_CarEnvironmentMapUpdateData (0x870CBC): the world's scenery within 64 m drawn into the cube's faces, with the sky and the lamps' glows; on in every preset with a cube. Off, the sky and the glows alone",
            ),
            Key::CarReflectionStrength => spec(
                "Car reflection strength",
                "car_reflection_strength",
                slider(0.00, 4.00, 0.25),
                1.0,
                Canon,
                "A multiplier on the cube's term, texA x alpha x 4 x cube x (EnvmapMin + EnvmapRange x d^EnvmapPower); 1.00 is the original's",
            ),
            Key::SkidLife => spec(
                "Skid marks' life, s",
                "skid_life",
                Kind::Slider {
                    min: 0.0,
                    max: 60.0,
                    step: Step::Add(1.0),
                    decimals: 0,
                },
                10.0,
                Ours,
                "Seconds a skid mark lasts after it was laid, fading over its last quarter; 0 is the original's, which never fade (10 by default)",
            ),
            Key::ShopPreviewDelay => spec(
                "Shop preview delay, s",
                "shop_preview_delay",
                Kind::Slider {
                    min: 0.0,
                    max: 3.0,
                    step: Step::Add(0.1),
                    decimals: 1,
                },
                2.0,
                Ours,
                "How long a shop's cursor rests on a part, a paint, a vinyl or a rim before the car is built with it; scrolling past builds nothing (2 s by default)",
            ),
            Key::Traffic => spec(
                "Traffic",
                "traffic_count",
                Kind::Choice {
                    labels: &TRAFFIC_LABELS,
                },
                0.0,
                Ours,
                "Original: free roam's and each race's own count, as the original's (0x4FE9F0, at most 16); 0 to 24 cars instead from the next load, 0 taking them off at once",
            ),
            Key::CareerOpponents => spec(
                "Career opponents",
                "career_opponents",
                Kind::Slider {
                    min: 0.0,
                    max: 3.0,
                    step: Step::Add(1.0),
                    decimals: 0,
                },
                3.0,
                Ours,
                "The most AI cars a career race puts on the grid after yours, each from its event's opponent slots; each loads a car and drives, so fewer buys frame rate and memory; from the next race",
            ),
            Key::TrafficFlash => spec(
                "Traffic flashes its lamps",
                "traffic_flash",
                Kind::Toggle,
                1.0,
                Ours,
                "A traffic car the player drives straight at flashes its headlamps off and on four times (ours; the original's traffic only sounds its horn)",
            ),
            Key::EffectsVolume => spec(
                "Sound Effects Volume",
                "effects_volume",
                Kind::Slider {
                    min: 0.0,
                    max: 100.0,
                    step: Step::Add(5.0),
                    decimals: 0,
                },
                100.0,
                Canon,
                "OPT_AUDIO_SFX_VOL, 1.0 (0x49A7C0, 0x83AA38): the world's sounds, the racers' engines, traffic, the collisions and the nitrous through the mix maps' MasterVol (N70, N35)",
            ),
            Key::TireVolume => spec(
                "Tire Volume",
                "tire_volume",
                Kind::Slider {
                    min: 0.0,
                    max: 100.0,
                    step: Step::Add(5.0),
                    decimals: 0,
                },
                100.0,
                Canon,
                "OPT_AUDIO_TIRE_VOL, 1.0 (0x49A860, 0x83AA40): every car's skids and the road's tyre sounds through the mix maps' MasterVol; the engine's tyre duck follows it (N70, N35)",
            ),
        }
    }
}

/// A Performance row: the original's packages, stock by default.
/// The value of every setting, and its default.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    values: [f32; KEY_COUNT],
    defaults: [f32; KEY_COUNT],
    /// The EA Trax screen's rows as `music_playlist::TraxOptions::to_line`
    /// writes them, `None` at the original's defaults (the options half of
    /// the profile, `0x83ACB8`; ours: kept with the settings).
    trax: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self::new()
    }
}

/// How a setting row's value is drawn (ours).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValueShade {
    /// As the list draws it, " *" after a value off its default.
    Marked,
    /// A Developer page's value at its default: the list's blue.
    Default,
    /// A Developer page's value off its default: orange.
    Changed,
}

/// A setting row's look on `page` (ours): its name in the list's blue
/// where the original's options lack the row (the port's own rows, and
/// every Developer page's), and its value's shade, by colour on the
/// Developer pages, Sound Levels among them.
pub fn row_look(page: Page, key: Key, settings: &Settings) -> (bool, ValueShade) {
    let developer = page.under_developer();
    let ours = developer || key.spec().source != Source::Canon;
    let shade = match (developer, settings.is_default(key)) {
        (false, _) => ValueShade::Marked,
        (true, true) => ValueShade::Default,
        (true, false) => ValueShade::Changed,
    };
    (ours, shade)
}

/// Two values that print the same are the same setting.
const SAME: f32 = 1e-4;

/// Player > Camera's values in the original's order (`OPT_PLAYER_CAM_*`,
/// `0x502540`'s 0 to 4: Bumper, Hood, Close, Far, Super Far), then Swivel
/// (ours) where the original wraps back to Bumper.
pub const CAMERA_LABELS: [&str; 6] = ["Bumper", "Hood", "Close", "Far", "Super Far", "Swivel"];
/// Far, the camera's default (`0x5025B0`, the block's `+0x10` = 3).
pub const CAMERA_FAR: f32 = 3.0;
/// Super Far, which the original's row offers only where `0x502540`'s
/// cycle reaches 4: a drift race, a drift test run or a downhill drift's
/// track.
pub const CAMERA_SUPER_FAR: f32 = 4.0;

/// The Traffic row's steps: the original's own count, then 0 to 24 cars
/// (ours).
const TRAFFIC_LABELS: [&str; 26] = [
    "Original", "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
    "15", "16", "17", "18", "19", "20", "21", "22", "23", "24",
];

impl Settings {
    /// Every setting at its default.
    pub fn new() -> Self {
        let defaults = Key::ALL.map(|key| key.spec().default);
        Settings {
            values: defaults,
            defaults,
            trax: None,
        }
    }

    pub fn get(&self, key: Key) -> f32 {
        self.values[key.index()]
    }

    /// The EA Trax rows' line, if off the defaults.
    pub fn trax(&self) -> Option<&str> {
        self.trax.as_deref()
    }

    /// The EA Trax rows' line; `None` the defaults.
    pub fn set_trax(&mut self, line: Option<String>) {
        self.trax = line;
    }

    /// A toggle's state.
    pub fn on(&self, key: Key) -> bool {
        self.get(key) >= 0.5
    }

    /// Whether the body takes the tyres' weight transfer
    /// ([`Key::WeightTransfer`]), `street_x` the race or test run's mode.
    pub fn weight_transfer(&self, street_x: bool) -> bool {
        match self.get(Key::WeightTransfer).round() as i32 {
            0 => true,
            1 => !street_x,
            _ => false,
        }
    }

    /// The Traffic row's count: `None` for the original's own (free roam's
    /// and each race's), else 0 to 24 cars (ours).
    pub fn traffic_count(&self) -> Option<usize> {
        match self.get(Key::Traffic).round().max(0.0) as usize {
            0 => None,
            step => Some(step - 1),
        }
    }

    /// Whether any traffic runs: every count but 0.
    pub fn traffic_on(&self) -> bool {
        self.traffic_count() != Some(0)
    }

    /// The options' seven volumes, 0 to 1, as `0x469050` copies them from
    /// `0x83AA28` into the sound manager (`+0x38`): Master, Speech & Movie,
    /// Menu Music, Game Music, Sound Effects, Engine, Tire. The mix maps'
    /// MasterVol reads them (`0x471970`, `mix_wiring::Frame::volume`).
    pub fn volumes(&self) -> [f32; 7] {
        [
            Key::MasterVolume,
            Key::SpeechVolume,
            Key::MenuMusicVolume,
            Key::GameMusicVolume,
            Key::EffectsVolume,
            Key::EngineVolume,
            Key::TireVolume,
        ]
        .map(|key| (self.get(key) / 100.0).clamp(0.0, 1.0))
    }

    pub fn default_of(&self, key: Key) -> f32 {
        self.defaults[key.index()]
    }

    /// Held to the setting's range, or to on and off; returns what it took.
    pub fn set(&mut self, key: Key, value: f32) -> f32 {
        let value = clamp_to(key, value);
        self.values[key.index()] = value;
        value
    }

    /// Makes `value` the default and the value: the car's own handling at
    /// boot and after a car switch, the audio port's level, the streaming
    /// switch's boot state.
    pub fn adopt_default(&mut self, key: Key, value: f32) {
        let value = clamp_to(key, value);
        self.defaults[key.index()] = value;
        self.values[key.index()] = value;
    }

    /// The Language row's language (ours).
    pub fn language(&self) -> crate::language::Language {
        crate::language::Language::from_choice(self.get(Key::Language))
    }

    /// What the original's switch (`0x512360`) sets with a new language:
    /// the speedometer's units, MPH in English and KM/H in every other
    /// (`0x83AA1A`), as default and value. Called when the Language row's
    /// language replaces the one shown; returns it.
    pub fn follow_language(&mut self) -> crate::language::Language {
        let language = self.language();
        self.adopt_default(Key::SpeedUnits, if language.kmh() { 1.0 } else { 0.0 });
        language
    }

    /// Back to the default; returns it.
    pub fn reset(&mut self, key: Key) -> f32 {
        let value = self.default_of(key);
        self.set(key, value)
    }

    /// One step left (`direction` < 0) or right. A step that would cross the
    /// default stops on it, so the default is always reachable exactly. A
    /// toggle flips.
    pub fn adjust(&mut self, key: Key, direction: i32) -> f32 {
        let old = self.get(key);
        let step = match key.spec().kind {
            Kind::Toggle => return self.set(key, if self.on(key) { 0.0 } else { 1.0 }),
            Kind::Choice { labels } => {
                let next = old.round() + direction.signum() as f32;
                let last = labels.len().saturating_sub(1) as f32;
                // The original's rows step round (`0x49AF20`, `0x49B0B0`,
                // `0x49AFE0`, `0x4C4450`, `0x49AB80`, `0x49B170`,
                // `0x502540`): LEFT at the first value to the last, RIGHT
                // at the last to the first. The port's own rows stop.
                let next = match (key.wraps(), next) {
                    (true, n) if n < 0.0 => last,
                    (true, n) if n > last => 0.0,
                    (_, n) => n,
                };
                return self.set(key, next);
            }
            Kind::Slider { step, .. } => step,
        };
        if direction == 0 {
            return old;
        }
        let up = direction > 0;
        let raw = match step {
            Step::Add(amount) => {
                let moved = if up { old + amount } else { old - amount };
                // Keep 0.35 from printing as 0.34999.
                (moved / SAME).round() * SAME
            }
        };
        let default = self.default_of(key);
        let crossed = (old < default - SAME && raw > default + SAME)
            || (old > default + SAME && raw < default - SAME);
        let landed = (raw - default).abs() <= SAME;
        self.set(key, if crossed || landed { default } else { raw })
    }

    pub fn is_default(&self, key: Key) -> bool {
        (self.get(key) - self.default_of(key)).abs() <= SAME
    }

    /// The settings away from their default.
    pub fn tuned(&self) -> impl Iterator<Item = Key> + '_ {
        Key::ALL.into_iter().filter(|&key| !self.is_default(key))
    }

    pub fn any_tuned(&self) -> bool {
        self.tuned().next().is_some()
    }

    /// `name=value(default)` for every setting away from its default, or
    /// `none`: what a mark and a pause write, so a note on the device says
    /// what was tuned when it was made.
    pub fn tuned_summary(&self) -> String {
        let parts = self
            .tuned()
            .map(|key| {
                format!(
                    "{}={}({})",
                    key.spec().log,
                    self.format_value(key, self.get(key)),
                    self.format_value(key, self.default_of(key)),
                )
            })
            .collect::<Vec<_>>();
        if parts.is_empty() {
            "none".to_string()
        } else {
            parts.join(" ")
        }
    }

    /// `name=value` for each of `keys`.
    pub fn summary(&self, keys: &[Key]) -> String {
        keys.iter()
            .map(|&key| format!("{}={}", key.spec().log, self.format(key)))
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// The value as the menu prints it.
    pub fn format(&self, key: Key) -> String {
        self.format_value(key, self.get(key))
    }

    /// A value of `key`'s as the menu prints it.
    pub fn format_value(&self, key: Key, value: f32) -> String {
        match key.spec().kind {
            Kind::Toggle => if value >= 0.5 { "On" } else { "Off" }.to_string(),
            Kind::Slider { decimals, .. } => format!("{:.*}", usize::from(decimals), value),
            Kind::Choice { labels } => labels
                .get(value.round().max(0.0) as usize)
                .copied()
                .unwrap_or("?")
                .to_string(),
        }
    }

    /// Where the value sits along the slider's bar, 0 to 1: on a log scale
    /// for a slider that steps by a factor, so each press moves it as far.
    pub fn fraction(&self, key: Key) -> f32 {
        bar_fraction(key, self.get(key))
    }

    /// Where the default sits along the bar, for its tick.
    pub fn default_fraction(&self, key: Key) -> f32 {
        bar_fraction(key, self.default_of(key))
    }
}

fn clamp_to(key: Key, value: f32) -> f32 {
    let value = if value.is_finite() {
        value
    } else {
        key.spec().default
    };
    match key.spec().kind {
        Kind::Toggle => {
            if value >= 0.5 {
                1.0
            } else {
                0.0
            }
        }
        Kind::Slider { min, max, .. } => value.clamp(min, max),
        Kind::Choice { labels } => value
            .round()
            .clamp(0.0, labels.len().saturating_sub(1) as f32),
    }
}

fn bar_fraction(key: Key, value: f32) -> f32 {
    match key.spec().kind {
        Kind::Toggle => {
            if value >= 0.5 {
                1.0
            } else {
                0.0
            }
        }
        Kind::Slider { min, max, .. } => ((value - min) / (max - min).max(1e-6)).clamp(0.0, 1.0),
        Kind::Choice { labels } => {
            (value / labels.len().saturating_sub(1).max(1) as f32).clamp(0.0, 1.0)
        }
    }
}

/// A page's name ([`Page::name`]), where the port draws one: the row that
/// opens it in a list, the options list's second header over it, the
/// runtime's own heading where a package is missing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageName {
    /// The original's label for the screen (its header, or the icon that
    /// opens it), by name, read by hash: nothing where a file lacks it.
    Label(&'static str),
    /// The port's own page, in English (`fe_text::PORT_OWN`): the
    /// Developer pages and the Vita's controls pages.
    Own(&'static str),
    /// A screen the original titles itself, in its package or its code:
    /// no name of the page's.
    Screen,
}

/// A page of the menu: the original's pause tree (`UI_Pause.fng`,
/// `tools/research-run44/MENUS.md`), with the garage it keeps hidden in
/// retail, the Controls screen its main menu has, and the runtime's own
/// settings kept apart under Developer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Root,
    /// A career race's pause (N4, ours): Resume, Restart Race and Quit
    /// Race, a list `main.rs` fills.
    RaceMenu,
    /// Developer > Races (ours, for test runs): every career race the
    /// port holds the region of, a list `main.rs` fills; X starts one.
    Races,
    /// Developer > Movies (ours, item 170): every movie on the card, a list
    /// `main.rs` fills; X plays one.
    Movies,
    /// Developer > Test List (ours): the build's What to test, one row a
    /// test by its title, a list `main.rs` fills from `test_list`; X opens
    /// the test's own page.
    TestList,
    /// A test's own page (ours, the Author's ask of 2026-12-14): its Status
    /// and Comment rows, then its text, a list `main.rs` fills from
    /// `test_list::page_rows`.
    TestItem,
    /// Cheats (ours, the Author's ask of 2026-12-15): every cheat with On
    /// or Off, Money an empty field, a list `main.rs` fills from
    /// `cheat_codes::page_rows`. Free roam's chord opens it; CIRCLE
    /// resumes, as the root does.
    Cheats,
    /// A race's prompt (`UI_EngageRaceDialog`, N4a): Accept and Decline,
    /// the race's details over them, Decline first (`0x499C4C`).
    RacePrompt,
    /// "Jump to Garage": the crib's Car Select, Change Parts and Performance
    /// Tuning.
    Garage,
    /// A list `main.rs` fills: the original's crib (`UI_CareerCrib.fng`,
    /// `0x4AF820`, `career_crib`), where a career starts after D-Day.
    Crib,
    /// Lists `main.rs` fills: the crib's View Rewards (`career_rewards`):
    /// the reward options, a gallery (its mode `main.rs`'s) and the signed
    /// sponsors.
    RewardOptions,
    RewardGallery,
    RewardSponsors,
    /// A list `main.rs` fills: the player cars.
    CarSelect,
    /// A list `main.rs` fills: the Body shop's slots (`car_body`).
    BodyShop,
    /// A list `main.rs` fills: one slot's parts.
    BodyParts,
    /// A list `main.rs` fills: the nine categories the performance shop
    /// sells (`UI_ChoosePerformanceCategory.fng`).
    Performance,
    /// A list `main.rs` fills: one category's packages, the individual
    /// parts and stock (`UI_ChoosePerformancePackage.fng`).
    PerfPackage,
    /// A list `main.rs` fills: one category's parts, one at a time
    /// (`UI_BuyPerformanceParts.fng`).
    PerfParts,
    /// A list `main.rs` fills: the dyno's Mode Select, the five profiles
    /// (`UI_PerformanceTuning_Setting.fng`, item 80).
    TuneModes,
    /// A list `main.rs` fills: the dyno's MAIN (`UI_PerformanceDyno_MAIN.fng`).
    TuneMain,
    /// A list `main.rs` fills: Tune Settings' seven categories
    /// (`UI_PerformanceTuning_Master.fng`).
    TuneCategories,
    /// A list `main.rs` fills: one category's sliders
    /// (`UI_PerformanceTuning_Sliders.fng`, `_Drivetrain`, `_Graph`, `_NOS`).
    TuneSliders,
    /// A list `main.rs` fills: the dyno's run, its Chart and Results
    /// (`UI_PerformanceDyno_Chart.fng`, `_Results`).
    Dyno,
    Options,
    Audio,
    Display,
    Gameplay,
    Player,
    /// LAN Main's Options' last page (`0x4B81A0`).
    LanOptions,
    Controls,
    /// A list `main.rs` fills: the actions and their inputs
    /// (`pad_bindings`).
    Bindings,
    /// A list `main.rs` fills: the menus', shops' and World Map's actions
    /// and their inputs (`pad_bindings::MenuAction`, item 95).
    MenuBindings,
    /// A list `main.rs` fills: the driving actions as a drag test run reads
    /// them (`pad_bindings::Scheme::Drag`, ours).
    DragBindings,
    Stick,
    /// The right stick's calibration (ours).
    RightStick,
    Developer,
    /// A list `main.rs` fills: [`TELEPORTS`].
    Teleport,
    CarLights,
    CarLook,
    Handling,
    WorldLight,
    Streaming,
    Camera,
    /// Each sound's level (item 91).
    SoundLevels,
    /// A list `main.rs` fills: the original's World Map
    /// (`UI_InGame_WorldMap.fng`), the car and the shops' doors.
    WorldMap,
    /// A list `main.rs` fills: the Graphics shop's rows, Paint, Vinyls,
    /// Decals and Purchase Setup (`UI_ChoosePaintCategory.fng`).
    GraphicsShop,
    /// A list `main.rs` fills: the paint screen's nine areas, base to
    /// muffler tip (`UI_Paint.fng`'s icon row, `0x53BD50`).
    PaintAreas,
    /// A list `main.rs` fills: one area's swatches of one brand
    /// (`UI_Paint.fng`).
    Paint,
    /// A list `main.rs` fills: the Car Specialties shop's rows
    /// (`UI_ICEMAIN.fng`).
    Specialties,
    /// A list `main.rs` fills: one row's parts.
    SpecialtyParts,
    /// A list `main.rs` fills: the rim brands (`UI_ChooseRimBrand.fng`,
    /// `0x546520`), the Body shop's Rims row.
    RimBrands,
    /// A list `main.rs` fills: one brand's styles, and each style's sizes
    /// (`UI_Rims_Browser.fng`, `0x55F340`).
    Rims,
    /// A list `main.rs` fills: the spinners' styles and sizes, the Car
    /// Specialties shop's Spinners row (`UI_ChooseSpinner.fng`, `0x560D30`).
    Spinners,
    /// A list `main.rs` fills: the four vinyl layers
    /// (`UI_ChooseVinylLayer.fng`, `0x548450`).
    VinylLayers,
    /// A list `main.rs` fills: the 28 vinyl categories, the parts browser in
    /// its vinyl mode (`0x546030`).
    VinylCategories,
    /// A list `main.rs` fills: one category's vinyls (`0x545920`).
    Vinyls,
    /// A list `main.rs` fills: a remapped vinyl's colours, `UI_Paint` in its
    /// vinyl-colour mode (`0x53BD50`).
    VinylColours,
    /// A list `main.rs` fills: the Decal Shop's zones, a door's positions or
    /// a quarter panel's layouts (`UI_DecalMain.fng`, `0x5469F0`).
    DecalZones,
    /// A list `main.rs` fills: the decals for one position
    /// (`UI_DecalsOverlay.fng`, `0x560250`).
    Decals,
    /// A list `main.rs` fills: the Car Specialties shop's Neon page, its
    /// underglow, engine and trunk rows (`UI_CustomNeonMain.fng`,
    /// `0x548010`).
    Neon,
    /// A list `main.rs` fills: the Trunk Audio row's Trunk Layout and Audio
    /// Components (`0x55BFB0`, mode 3).
    TrunkAudio,
    /// A list `main.rs` fills: the positions the fitted layout offers,
    /// "Trunk Slot n" (modes 4 and 5).
    TrunkSlots,
    /// A list `main.rs` fills: a unique part's choices
    /// (`UI_ChooseUniquePart.fng`, `0x561720`), the task's shop entered
    /// (`0x54CAF0`, state 4); CIRCLE asks [`Page::UniqueSkip`].
    UniqueChoice,
    /// The skip's question (`GenericDialog_SMALL.fng`,
    /// `CUSTOMIZE_CONFIRM_DONT_CHOOSE_UNIQUE`): Yes loses the part, No (and
    /// CIRCLE) back to the choices.
    UniqueSkip,
    /// The crib's World Map (`UI_CareerWorldMap.fng`, item 70,
    /// `crate::career_crib_map`), its own screen and selection; BACK to the
    /// crib.
    CribMap,
}

pub const PAGE_COUNT: usize = 66;

/// One row of a page that is not a list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry {
    Setting(Key),
    Open(Page),
    /// "Return to Explore Mode": the menu closes.
    Resume,
    /// Saves the game now, whatever Gameplay > Save says (ours: the
    /// original saves at its save points and from its Profile Manager).
    SaveNow,
    /// Developer > Streaming's Start new career (item 70, ours): a new
    /// career at New career at's spot, after a question.
    NewCareer,
    /// "Quit to Main Menu" (`0x4C2820`): asked first, as a race's is
    /// (`race_pause::Ask::Quit`).
    Exit,
    /// Free roam's "Replay" (`0x4C2640`, `INGAME_ICON_REPLAY`): always
    /// greyed, shown and never selected ([`greyed_entry`]). Its gate wants
    /// an `INSTANT_REPLAY` held (`+0xB8`), and the recorder takes none
    /// outside a race (`0x57AAD0` returns while `0x89E7B0` is 0).
    Replay,
}

impl Page {
    pub const ALL: [Page; PAGE_COUNT] = [
        Page::Root,
        Page::RaceMenu,
        Page::Races,
        Page::Movies,
        Page::TestList,
        Page::TestItem,
        Page::Cheats,
        Page::RacePrompt,
        Page::Garage,
        Page::Crib,
        Page::RewardOptions,
        Page::RewardGallery,
        Page::RewardSponsors,
        Page::CarSelect,
        Page::BodyShop,
        Page::BodyParts,
        Page::Performance,
        Page::PerfPackage,
        Page::PerfParts,
        Page::TuneModes,
        Page::TuneMain,
        Page::TuneCategories,
        Page::TuneSliders,
        Page::Dyno,
        Page::Options,
        Page::Audio,
        Page::Display,
        Page::Gameplay,
        Page::Player,
        Page::LanOptions,
        Page::Controls,
        Page::Bindings,
        Page::MenuBindings,
        Page::DragBindings,
        Page::Stick,
        Page::RightStick,
        Page::Developer,
        Page::Teleport,
        Page::CarLights,
        Page::CarLook,
        Page::Handling,
        Page::WorldLight,
        Page::Streaming,
        Page::Camera,
        Page::SoundLevels,
        Page::WorldMap,
        Page::GraphicsShop,
        Page::PaintAreas,
        Page::Paint,
        Page::Specialties,
        Page::SpecialtyParts,
        Page::RimBrands,
        Page::Rims,
        Page::Spinners,
        Page::VinylLayers,
        Page::VinylCategories,
        Page::Vinyls,
        Page::VinylColours,
        Page::DecalZones,
        Page::Decals,
        Page::Neon,
        Page::TrunkAudio,
        Page::TrunkSlots,
        Page::UniqueChoice,
        Page::UniqueSkip,
        Page::CribMap,
    ];

    fn index(self) -> usize {
        self as usize
    }

    /// The rows of a page that is not a list; a list's rows come from
    /// `main.rs`.
    pub fn entries(self) -> &'static [Entry] {
        use Entry::{Exit, NewCareer, Open, Replay, Resume, SaveNow, Setting};
        match self {
            // The original's rows (`0x4C2900`, MENUS.md 1.1), each an icon
            // in the pause screen's scroller: Explore, Jump to Garage (hidden
            // in retail), Options, Replay (greyed) and Quit. Ours: the
            // Garage (the port's crib row) and the World Map, the
            // original's own screen, a button there.
            Page::Root => &[
                Resume,
                Open(Page::Garage),
                Open(Page::WorldMap),
                Open(Page::Options),
                Replay,
                Exit,
            ],
            Page::Garage => &[
                Open(Page::CarSelect),
                Open(Page::BodyShop),
                Open(Page::Specialties),
                Open(Page::GraphicsShop),
                Open(Page::Performance),
                Open(Page::TuneModes),
            ],
            // The original's four, its main menu's Controls, and the runtime's
            // own settings last; a public build has no Developer.
            #[cfg(not(feature = "public"))]
            Page::Options => &[
                Open(Page::Audio),
                Open(Page::Display),
                Open(Page::Gameplay),
                Open(Page::Player),
                Open(Page::Controls),
                Open(Page::Developer),
            ],
            #[cfg(feature = "public")]
            Page::Options => &[
                Open(Page::Audio),
                Open(Page::Display),
                Open(Page::Gameplay),
                Open(Page::Player),
                Open(Page::Controls),
            ],
            // The original's rows the runtime has, in its order (`0x4B6E60`'s
            // seven sliders; its Audio Mode is not here), then the EA Trax
            // screen's order.
            Page::Audio => &[
                Setting(Key::MasterVolume),
                Setting(Key::MenuMusicVolume),
                Setting(Key::GameMusicVolume),
                Setting(Key::SpeechVolume),
                Setting(Key::EffectsVolume),
                Setting(Key::TireVolume),
                Setting(Key::EngineVolume),
                Setting(Key::MusicOrder),
            ],
            // The original's Customize Display Settings rows the port has,
            // in `0x4B6510`'s order (Car Shadow `0x792178` to Rain
            // `0x792660`); the reflections', Car Geometry Detail, Road
            // Reflection Detail, Fog, Texture Filtering and VSync it has
            // not here. Ours after them; the
            // multisampling row under the original's Full Screen
            // Anti-Aliasing label (`OPT_FSAA`, `0x49C1B3`), its values ours.
            Page::Display => &[
                Setting(Key::CarShadow),
                Setting(Key::CarHeadlight),
                Setting(Key::Crowd),
                Setting(Key::WorldDetail),
                Setting(Key::LightTrails),
                Setting(Key::LampGlow),
                Setting(Key::ParticleSystem),
                Setting(Key::MotionBlur),
                Setting(Key::DepthOfField),
                Setting(Key::RainTint),
                Setting(Key::HorizonFog),
                Setting(Key::OverBright),
                Setting(Key::EnhancedContrast),
                Setting(Key::RainSplatter),
                // Ours, after the original's rows (item 94's multisampling
                // under the original's FSAA label).
                Setting(Key::ViewDistance),
                Setting(Key::AntiAliasing),
                Setting(Key::KeepAwake),
            ],
            // The pause's order (`0x4C38F0`): Career Difficulty first, the
            // career's alone (`0x500B60`), then Jump Camera, Rearview
            // Mirror, Speedometer Units and the maps' and saving's rows.
            Page::Gameplay => &[
                Setting(Key::CareerDifficulty),
                Setting(Key::JumpCamera),
                Setting(Key::RearviewMirror),
                Setting(Key::SpeedUnits),
                Setting(Key::MapMode),
                Setting(Key::RaceMapMode),
                Setting(Key::SaveMode),
                // Ours, after the original's rows.
                Setting(Key::WeightTransfer),
                SaveNow,
            ],
            // The pause's order (`0x4C4740`); Feedback a paired
            // controller's motors' (`pad_rumble`).
            Page::Player => &[
                Setting(Key::Transmission),
                Setting(Key::StabilityControl),
                Setting(Key::CameraView),
                Setting(Key::Feedback),
                Setting(Key::Gauges),
                Setting(Key::RacePosition),
                Setting(Key::LapInfo),
                Setting(Key::SplitTime),
                Setting(Key::Leaderboard),
                Setting(Key::Score),
            ],
            // `0x4B81A0`, in its order.
            Page::LanOptions => &[
                Setting(Key::ShowPlayerNames),
                Setting(Key::BadConnectionWarning),
            ],
            Page::Controls => &[
                Open(Page::Bindings),
                Open(Page::DragBindings),
                Open(Page::MenuBindings),
                Open(Page::Stick),
                Open(Page::RightStick),
            ],
            Page::Stick => &[
                Setting(Key::Steering),
                Setting(Key::StickDeadZone),
                Setting(Key::StickFineRange),
                Setting(Key::StickFineOutput),
            ],
            Page::RightStick => &[
                Setting(Key::RightStickDeadZone),
                Setting(Key::RightStickFineRange),
                Setting(Key::RightStickFineOutput),
            ],
            Page::Developer => &[
                Open(Page::TestList),
                Open(Page::Teleport),
                Open(Page::CarLights),
                Open(Page::CarLook),
                Open(Page::Handling),
                Open(Page::WorldLight),
                Open(Page::Streaming),
                Open(Page::Camera),
                Open(Page::SoundLevels),
                Open(Page::Races),
                Open(Page::Movies),
            ],
            Page::CarLights => &[Setting(Key::Headlights), Setting(Key::RearLights)],
            Page::CarLook => &[
                Setting(Key::CarReflection),
                Setting(Key::CarReflectionCube),
                Setting(Key::CarReflectionScenery),
                Setting(Key::CarReflectionStrength),
                Setting(Key::SkidLife),
            ],
            Page::Handling => &[
                Setting(Key::PhysicsPerFrame),
                Setting(Key::PadSteering),
                Setting(Key::DrawnWalls),
            ],
            Page::WorldLight => &[
                Setting(Key::Emissive),
                Setting(Key::RoadReflection),
                Setting(Key::RainFog),
                Setting(Key::OverBrightDepth),
            ],
            Page::SoundLevels => &[
                Setting(Key::SoundGear),
                Setting(Key::SoundTurbo),
                Setting(Key::SoundSweetener),
                Setting(Key::SoundNitrous),
                Setting(Key::SoundTraffic),
                Setting(Key::SoundWorld),
                Setting(Key::SoundRain),
            ],
            Page::Streaming => &[
                Setting(Key::CookOnDevice),
                Setting(Key::LeanDraw),
                Setting(Key::Traffic),
                Setting(Key::TrafficOnSpareCores),
                Setting(Key::AllocSampler),
                Setting(Key::CareerOpponents),
                Setting(Key::FreeRoamRacerCount),
                Setting(Key::LanTest),
                Setting(Key::DynoScene),
                Setting(Key::TrafficFlash),
                Setting(Key::CareerStart),
                NewCareer,
            ],
            Page::Camera => &[
                Setting(Key::FieldOfView),
                Setting(Key::ShopPreviewDelay),
                Setting(Key::StatusLines),
                Setting(Key::Clocks),
                Setting(Key::ParameterBuffer),
                Setting(Key::GpuTimer),
            ],
            Page::CarSelect
            | Page::Crib
            | Page::RewardOptions
            | Page::RewardGallery
            | Page::RewardSponsors
            | Page::RaceMenu
            | Page::Races
            | Page::Movies
            | Page::TestList
            | Page::TestItem
            | Page::Cheats
            | Page::RacePrompt
            | Page::Teleport
            | Page::BodyShop
            | Page::BodyParts
            | Page::Performance
            | Page::PerfPackage
            | Page::PerfParts
            | Page::Bindings
            | Page::MenuBindings
            | Page::DragBindings
            | Page::WorldMap
            | Page::CribMap
            | Page::GraphicsShop
            | Page::PaintAreas
            | Page::Paint
            | Page::Specialties
            | Page::SpecialtyParts
            | Page::Neon
            | Page::TrunkAudio
            | Page::TrunkSlots
            | Page::UniqueChoice
            | Page::UniqueSkip
            | Page::RimBrands
            | Page::Rims
            | Page::Spinners
            | Page::VinylLayers
            | Page::VinylCategories
            | Page::Vinyls
            | Page::VinylColours
            | Page::DecalZones
            | Page::Decals
            | Page::TuneModes
            | Page::TuneMain
            | Page::TuneCategories
            | Page::TuneSliders
            | Page::Dyno => &[],
        }
    }

    /// Filled by `main.rs` rather than by [`Self::entries`].
    pub fn is_list(self) -> bool {
        matches!(
            self,
            Page::CarSelect
                | Page::Crib
                | Page::RewardOptions
                | Page::RewardGallery
                | Page::RewardSponsors
                | Page::RaceMenu
                | Page::Races
                | Page::Movies
                | Page::TestList
                | Page::TestItem
                | Page::Cheats
                | Page::RacePrompt
                | Page::Teleport
                | Page::BodyShop
                | Page::BodyParts
                | Page::Performance
                | Page::PerfPackage
                | Page::PerfParts
                | Page::Bindings
                | Page::MenuBindings
                | Page::DragBindings
                | Page::WorldMap
                | Page::CribMap
                | Page::GraphicsShop
                | Page::PaintAreas
                | Page::Paint
                | Page::Specialties
                | Page::SpecialtyParts
                | Page::Neon
                | Page::TrunkAudio
                | Page::TrunkSlots
                | Page::UniqueChoice
                | Page::UniqueSkip
                | Page::RimBrands
                | Page::Rims
                | Page::Spinners
                | Page::VinylLayers
                | Page::VinylCategories
                | Page::Vinyls
                | Page::VinylColours
                | Page::DecalZones
                | Page::Decals
                | Page::TuneModes
                | Page::TuneMain
                | Page::TuneCategories
                | Page::TuneSliders
                | Page::Dyno
        )
    }

    /// Whether `key` is set only on Developer's pages: one of them holds it,
    /// and no other page nor the front end's own lists do (Language is
    /// the first start's and the front end's, never a pause page's). A
    /// public build, which has no Developer, keeps such a key at its
    /// default whatever a settings file says.
    pub fn developer_only(key: Key) -> bool {
        static ONLY: std::sync::OnceLock<[bool; KEY_COUNT]> = std::sync::OnceLock::new();
        ONLY.get_or_init(|| {
            let mut developer = [false; KEY_COUNT];
            let mut elsewhere = [false; KEY_COUNT];
            let keys = |entries: &[Entry], into: &mut [bool; KEY_COUNT]| {
                for entry in entries {
                    if let Entry::Setting(key) = entry {
                        into[key.index()] = true;
                    }
                }
            };
            for page in Page::ALL {
                if page.under_developer() {
                    keys(page.entries(), &mut developer);
                } else {
                    keys(page.entries(), &mut elsewhere);
                }
            }
            for list in [
                GAMEPLAY_FRONT_END,
                PLAYER_FRONT_END,
                AUDIO_FRONT_END,
                GAMEPLAY_FREE_RUN,
            ] {
                keys(list, &mut elsewhere);
            }
            for key in FRONT_END_ONLY {
                elsewhere[key.index()] = true;
            }
            std::array::from_fn(|index| developer[index] && !elsewhere[index])
        })[key.index()]
    }

    /// Developer or a page under it: the runtime's own settings. A walk
    /// of at most every page: Unique Choice and Unique Skip are each
    /// other's parent.
    pub fn under_developer(self) -> bool {
        let mut page = self;
        for _ in 0..PAGE_COUNT {
            if page == Page::Developer {
                return true;
            }
            let up = page.parent();
            if up == page {
                return false;
            }
            page = up;
        }
        false
    }

    /// Where CIRCLE goes back to.
    pub fn parent(self) -> Page {
        match self {
            Page::Root
            | Page::Garage
            | Page::Crib
            | Page::Options
            | Page::WorldMap
            | Page::Cheats => Page::Root,
            Page::RaceMenu => Page::RaceMenu,
            Page::RacePrompt => Page::RacePrompt,
            Page::RewardOptions | Page::CribMap => Page::Crib,
            Page::RewardGallery | Page::RewardSponsors => Page::RewardOptions,
            Page::CarSelect
            | Page::BodyShop
            | Page::Performance
            | Page::GraphicsShop
            | Page::Specialties => Page::Garage,
            Page::PaintAreas | Page::VinylLayers | Page::DecalZones => Page::GraphicsShop,
            Page::Paint => Page::PaintAreas,
            Page::Decals => Page::DecalZones,
            Page::VinylCategories | Page::VinylColours => Page::VinylLayers,
            Page::Vinyls => Page::VinylCategories,
            Page::SpecialtyParts | Page::Spinners | Page::Neon | Page::TrunkAudio => {
                Page::Specialties
            }
            Page::TrunkSlots => Page::TrunkAudio,
            Page::UniqueChoice => Page::UniqueSkip,
            Page::UniqueSkip => Page::UniqueChoice,
            Page::BodyParts | Page::RimBrands => Page::BodyShop,
            Page::Rims => Page::RimBrands,
            Page::PerfPackage => Page::Performance,
            Page::PerfParts => Page::PerfPackage,
            Page::Audio
            | Page::Display
            | Page::Gameplay
            | Page::Player
            | Page::LanOptions
            | Page::Controls
            | Page::Developer => Page::Options,
            Page::Bindings
            | Page::MenuBindings
            | Page::DragBindings
            | Page::Stick
            | Page::RightStick => Page::Controls,
            Page::Teleport
            | Page::Races
            | Page::Movies
            | Page::TestList
            | Page::CarLights
            | Page::CarLook
            | Page::Handling
            | Page::WorldLight
            | Page::Streaming
            | Page::SoundLevels
            | Page::Camera => Page::Developer,
            Page::TestItem => Page::TestList,
            Page::TuneModes => Page::Garage,
            Page::TuneMain => Page::TuneModes,
            Page::TuneCategories | Page::Dyno => Page::TuneMain,
            Page::TuneSliders => Page::TuneCategories,
        }
    }

    /// Its name where the port draws one (the row that opens it in a list,
    /// the options list's second header, the runtime's own heading): the
    /// original's label for a screen it names so, the port's own English
    /// for its own pages, or nothing for a screen the original titles
    /// itself. See [`PageName`].
    pub fn name(self) -> PageName {
        use PageName::{Label, Own, Screen};
        match self {
            // `UI_Pause.fng`'s header, free roam's and a race's
            // (`0x4D9300`).
            Page::Root | Page::RaceMenu => Label("PAUSE_TITLE"),
            // `UI_PauseOptionsMain.fng`'s header (`0x4C3000`).
            Page::Options => Label("PAUSE_OPTIONS_TITLE"),
            // The icons that open them (`0x4C3000`, `0x4B6380`) and the
            // list's header over them (`0x4CF750`).
            Page::Audio => Label("OPT_AUDIO"),
            Page::Display => Label("OPT_DISPLAY"),
            Page::Gameplay => Label("OPT_GAMEPLAY"),
            Page::Player => Label("OPT_PLAYER"),
            // The front end's alone, in a LAN session (`0x4B81A0`).
            Page::LanOptions => Label("LAN_OPTIONS"),
            Page::Controls => Label(crate::options_canon::CONTROLS_LABEL),
            // The Vita's controls pages: the PC's Controls is one screen
            // of keys (`UI_Options_PC_Controller.fng`).
            Page::Bindings => Own("Driving Buttons"),
            Page::MenuBindings => Own("Menu Buttons"),
            Page::DragBindings => Own("Drag Buttons"),
            Page::Stick => Own("Left Stick"),
            Page::RightStick => Own("Right Stick"),
            // The runtime's own settings and lists.
            Page::Developer => Own("Developer"),
            Page::Teleport => Own("Teleport"),
            Page::Races => Own("Races"),
            Page::Movies => Own("Movies"),
            Page::TestList => Own("Test List"),
            // Its heading adds the test's own title (`main.rs`).
            Page::TestItem => Own("Test"),
            Page::Cheats => Own("Cheats"),
            Page::CarLights => Own("Car lights"),
            Page::CarLook => Own("Car look"),
            Page::Handling => Own("Handling model"),
            Page::WorldLight => Own("World light"),
            Page::Streaming => Own("Streaming"),
            Page::SoundLevels => Own("Sound Levels"),
            Page::Camera => Own("Screen"),
            // Each its own screen, titled by its package or its code: the
            // race's dialog, the garage's and the crib's screens, the
            // rewards', the shops', the World Map, the unique part's
            // choice and its question, and the tuning pages
            // (`tuning_title`).
            Page::RacePrompt
            | Page::Garage
            | Page::Crib
            | Page::RewardOptions
            | Page::RewardGallery
            | Page::RewardSponsors
            | Page::CarSelect
            | Page::BodyShop
            | Page::BodyParts
            | Page::Performance
            | Page::PerfPackage
            | Page::PerfParts
            | Page::TuneModes
            | Page::TuneMain
            | Page::TuneCategories
            | Page::TuneSliders
            | Page::Dyno
            | Page::WorldMap
            | Page::CribMap
            | Page::GraphicsShop
            | Page::PaintAreas
            | Page::Paint
            | Page::Specialties
            | Page::SpecialtyParts
            | Page::Neon
            | Page::TrunkAudio
            | Page::TrunkSlots
            | Page::UniqueChoice
            | Page::UniqueSkip
            | Page::RimBrands
            | Page::Rims
            | Page::Spinners
            | Page::VinylLayers
            | Page::VinylCategories
            | Page::Vinyls
            | Page::VinylColours
            | Page::DecalZones
            | Page::Decals => Screen,
        }
    }

    /// Its name in `strings` ([`Page::name`]): a label's text, nothing
    /// where a file lacks it (the package's own, which the port's rows
    /// do not draw); the port's own English; or nothing.
    pub fn text(self, strings: &crate::language::Strings) -> String {
        match self.name() {
            PageName::Label(label) => strings.label(label).unwrap_or_default().to_string(),
            PageName::Own(english) => english.to_string(),
            PageName::Screen => String::new(),
        }
    }

    /// The runtime's own heading, drawn only where the original's package
    /// is missing: the names on the path from the root, those with none
    /// left out.
    pub fn title(self, strings: &crate::language::Strings) -> String {
        let mut path = vec![self];
        while let Some(&last) = path.last() {
            if last == Page::Root {
                break;
            }
            path.push(last.parent());
        }
        path.reverse();
        path.iter()
            .map(|page| page.text(strings).to_uppercase())
            .filter(|name| !name.is_empty())
            .collect::<Vec<_>>()
            .join(" - ")
    }

    /// Its name in the run log's `pause_page` lines.
    pub fn log(self) -> &'static str {
        match self {
            Page::Root => "root",
            Page::RaceMenu => "race",
            Page::Races => "developer/races",
            Page::Movies => "developer/movies",
            Page::TestList => "developer/test-list",
            Page::TestItem => "developer/test-list/test",
            Page::Cheats => "cheats",
            Page::RacePrompt => "race/prompt",
            Page::Garage => "garage",
            Page::Crib => "crib",
            Page::RewardOptions => "rewards",
            Page::RewardGallery => "rewards/gallery",
            Page::RewardSponsors => "rewards/sponsors",
            Page::CarSelect => "garage/select",
            Page::BodyShop => "garage/body",
            Page::BodyParts => "garage/body/parts",
            Page::Performance => "garage/performance",
            Page::PerfPackage => "garage/performance/package",
            Page::PerfParts => "garage/performance/parts",
            Page::TuneModes => "garage/tuning",
            Page::TuneMain => "garage/tuning/main",
            Page::TuneCategories => "garage/tuning/settings",
            Page::TuneSliders => "garage/tuning/settings/category",
            Page::Dyno => "garage/tuning/dyno",
            Page::Options => "options",
            Page::Audio => "options/audio",
            Page::Display => "options/display",
            Page::Gameplay => "options/gameplay",
            Page::Player => "options/player",
            Page::LanOptions => "options/lan",
            Page::Controls => "options/controls",
            Page::Bindings => "options/controls/buttons",
            Page::MenuBindings => "options/controls/menu_buttons",
            Page::DragBindings => "options/controls/drag_buttons",
            Page::Stick => "options/controls/stick",
            Page::RightStick => "options/controls/right_stick",
            Page::Developer => "developer",
            Page::Teleport => "developer/teleport",
            Page::CarLights => "developer/lights",
            Page::CarLook => "developer/look",
            Page::Handling => "developer/handling",
            Page::WorldLight => "developer/light",
            Page::Streaming => "developer/streaming",
            Page::SoundLevels => "developer/sound_levels",
            Page::Camera => "developer/screen",
            Page::WorldMap => "world_map",
            Page::CribMap => "crib_map",
            Page::GraphicsShop => "garage/graphics",
            Page::PaintAreas => "garage/graphics/paint",
            Page::Paint => "garage/graphics/paint/swatches",
            Page::Specialties => "garage/specialties",
            Page::SpecialtyParts => "garage/specialties/parts",
            Page::Neon => "garage/specialties/neon",
            Page::TrunkAudio => "garage/specialties/trunk",
            Page::TrunkSlots => "garage/specialties/trunk/slots",
            Page::UniqueChoice => "unique/choice",
            Page::UniqueSkip => "unique/skip",
            Page::RimBrands => "garage/body/rims",
            Page::Rims => "garage/body/rims/styles",
            Page::Spinners => "garage/specialties/spinners",
            Page::VinylLayers => "garage/graphics/vinyls",
            Page::VinylCategories => "garage/graphics/vinyls/categories",
            Page::Vinyls => "garage/graphics/vinyls/list",
            Page::VinylColours => "garage/graphics/vinyls/colours",
            Page::DecalZones => "garage/graphics/decals",
            Page::Decals => "garage/graphics/decals/list",
        }
    }
}

/// The buttons pressed this frame, as the menu reads them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Buttons {
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
    /// X: open, pick, flip a toggle or reset a slider.
    pub cross: bool,
    /// SQUARE: every setting on the page back to its default.
    pub square: bool,
    /// CIRCLE or TRIANGLE: back to the parent page.
    pub back: bool,
}

impl Buttons {
    /// An engage dialog's buttons before its input-ready
    /// (`fe_screen_sounds::reaches`): BACK alone.
    pub fn before_focus(self) -> Buttons {
        Buttons {
            back: self.back,
            ..Buttons::default()
        }
    }
}

/// What one frame's buttons did.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Outcome {
    Nothing,
    /// The selection moved.
    Moved,
    /// Now showing this page.
    Opened(Page),
    Changed {
        key: Key,
        old: f32,
        new: f32,
    },
    /// SQUARE on a page: its settings are back at their defaults.
    PageReset(Page),
    /// X on a list page's row.
    Picked {
        page: Page,
        index: usize,
    },
    /// SQUARE on a list page's row: the World Map's Activate GPS.
    Marked {
        page: Page,
        index: usize,
    },
    /// "Return to Explore Mode".
    Resume,
    /// Gameplay's "Save Game Now".
    SaveNow,
    /// Developer > Streaming's "Start new career".
    NewCareer,
    /// "Quit to Main Menu" taken: its question opens (`0x4C2820`).
    Exit,
    /// BACK on Gameplay with Save moved as the original asks about
    /// ([`SaveAsk`]): the page stays until the question's Yes
    /// ([`Menu::confirm_back`]).
    AskSave(SaveAsk),
}

/// The original's questions on leaving Gameplay with Save moved (the
/// pause's `0x4A7F70` on BACK and START, the main menu's `0x49C690` on
/// BACK), against the flags the page found at its opening (`0x4C38F0`
/// keeps `0x844AD8` and `0x844AD9` at `+0x159` and `+0x15A`, the main
/// menu's `0x4B7310` at `+0x14F` and `+0x150`): Yes leaves,
/// No (and its BACK) stays on the page with Save as it is. Autosave sets
/// both flags, Prompt the first, Off neither (`0x49B170`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveAsk {
    /// The prompt's flag was set and is clear: Save to Off.
    NoSavePoint,
    /// Autosave's flag was clear and is set: Save to Autosave.
    AutosaveOn,
}

impl SaveAsk {
    /// What leaving asks, `at_open` and `now` Save's values (0 Autosave,
    /// 1 Prompt, 2 Off): the prompt's question first.
    pub fn on_leaving(at_open: f32, now: f32) -> Option<SaveAsk> {
        let prompt = |value: f32| value.round() as i32 != 2;
        let autosave = |value: f32| value.round() as i32 == 0;
        if prompt(at_open) && !prompt(now) {
            Some(SaveAsk::NoSavePoint)
        } else if autosave(now) && !autosave(at_open) {
            Some(SaveAsk::AutosaveOn)
        } else {
            None
        }
    }

    /// The question's text, `SAVELOAD_CONFIRM_NO_SAVEPOINT` or
    /// `SAVELOAD_CONFIRM_TURN_AUTOSAVE_ON`, through `0x558790` (`0x4A7F87`,
    /// `0x4A7FD8`): the default string where a file lacks it
    /// (`Strings::resolve`); its buttons Yes and No (`0xF770`, `0x61C`).
    pub fn body(self) -> u32 {
        match self {
            SaveAsk::NoSavePoint => 0x22BC_94AF,
            SaveAsk::AutosaveOn => 0xF356_8B86,
        }
    }
}

/// Which page is showing, and each page's selected row, kept while other
/// pages are visited.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Menu {
    page: Page,
    selected: [usize; PAGE_COUNT],
    /// Where Performance Tuning goes back to: the Garage, or the Performance
    /// shop's category screen, whose tenth row also opens it (`0x5304F0`,
    /// and `0x55A740` returning by `0x83A640`).
    tune_from: Page,
    /// A page another opened that BACK returns to it from (the crib's rows,
    /// ours), until it does or the menu opens elsewhere.
    back_to: Option<(Page, Page)>,
    /// The Garage page as the crib's Change Parts opens it: the career
    /// garage's customisation, [`CAR_SHOP`]; until BACK leaves it or the
    /// menu opens elsewhere.
    car_shop: bool,
    /// The boot's front end's settings pages (`front_end_menu`): Gameplay
    /// without Save Game Now, which only the career in the game can do
    /// ([`GAMEPLAY_FRONT_END`]; a ruling of 2026-11-30: a row that only
    /// refuses is taken off).
    front_end: bool,
    /// A Customize run's (`my_cars`): the Garage is the front end's garage,
    /// [`CUSTOMIZE_SHOP`], for the whole run.
    customize: bool,
    /// A Free Run's (`free_run`): [`FREE_RUN_ROOT`] and
    /// [`GAMEPLAY_FREE_RUN`], for the whole run.
    free_run: bool,
    /// A connected controller can vibrate (`pad_ports::vibrates`): without
    /// one Player > Feedback is greyed, shown and never selected, as the
    /// original's row is without a force-feedback device (`0x87078C`).
    vibration: bool,
    /// The race the pause is over ([`Menu::set_race`]): a drag, a tuning
    /// test run, and whether the camera's cycle reaches Super Far.
    race: RaceRows,
    /// Save as Gameplay found it at its opening ([`SaveAsk`]), kept while
    /// the page shows.
    save_at_open: Option<u8>,
    /// The list showing stops at its ends as the original's does, set by
    /// its caller each frame where only it knows the screen: the neon
    /// overlay's list (`0x55CAC0` stepping by `0x5437C0`), which its page,
    /// the Car Specialties shop's parts, now holds at with every row. See
    /// [`Menu::holds_at_ends`].
    list_holds: bool,
    /// The greyed end row a held step stopped on (`0x5390E0`: no live row
    /// that way, so on to the list's end, live or not), by page and row:
    /// kept there, not moved on as a page opened onto a greyed row is.
    greyed_end: Option<(Page, usize)>,
    /// A list page's greyed rows, by page ([`Menu::set_list_greyed`]): its
    /// caller's, as only it knows the list (a race's Replay without an
    /// instant, `0x4C2640`). Passed over and never taken, as
    /// [`greyed_entry`]'s rows are.
    list_greyed: Option<(Page, Vec<bool>)>,
    /// A profile is named (`0x502FE0`, the profile's `+0x20` that
    /// `0x502F40` sets with a name): without one Gameplay > Save steps past
    /// Autosave (`0x49B170`, [`crate::options_canon::save_step`]). Set by
    /// the caller each frame ([`Menu::set_profile_named`]); named until
    /// then.
    profile_named: bool,
}

/// A held list's step from `slot` of `rows` (`0x5390E0`): to the next row
/// that way that is `open`, else to the end row that way, open or not, and
/// none past it: `None` at that end already.
fn held_step(slot: usize, rows: usize, up: bool, open: &dyn Fn(usize) -> bool) -> Option<usize> {
    let end = if up { 0 } else { rows.checked_sub(1)? };
    if up {
        (0..slot).rev().find(|&at| open(at))
    } else {
        (slot + 1..rows).find(|&at| open(at))
    }
    .or((end != slot).then_some(end))
}

/// Whether `entry` is greyed: Feedback with no controller that vibrates
/// (`0x5B8240`, the row's enabled byte `+0x28`, which `0x538530` will not
/// select); free roam's Replay, whose greyed byte (`+0x20`) the pause's
/// scroller will not select (`0x52F840` with `+0x30` 0).
fn greyed_entry(entry: Entry, vibration: bool) -> bool {
    entry == Entry::Replay || entry == Entry::Setting(Key::Feedback) && !vibration
}

/// Options > Gameplay as the boot's front end shows it, in the main menu's
/// order (`0x4B7310`): Career Difficulty after Speedometer Units, no Save
/// Game Now.
pub const GAMEPLAY_FRONT_END: &[Entry] = &[
    Entry::Setting(Key::JumpCamera),
    Entry::Setting(Key::RearviewMirror),
    Entry::Setting(Key::SpeedUnits),
    Entry::Setting(Key::CareerDifficulty),
    Entry::Setting(Key::MapMode),
    Entry::Setting(Key::RaceMapMode),
    Entry::Setting(Key::SaveMode),
    // Ours, after the original's rows: Weight Transfer the Gameplay page's
    // own; Language last, which the front end alone loads the text and
    // fonts again for (`main.rs`'s `run_front_end`).
    Entry::Setting(Key::WeightTransfer),
    Entry::Setting(Key::Language),
];

/// The settings only the main menu's Options shows.
pub const FRONT_END_ONLY: [Key; 2] = [Key::AudioMode, Key::AskForTransmission];

/// Options > Player as the main menu shows it (`0x4B7CD0`'s rows, by their
/// vtables and label hashes): Transmission, Stability, Camera, Gauges,
/// Race Position, Lap Info, Split Time, Score, Leaderboard, Wheel Options
/// (`0x791E00`), Feedback (`0x791DB0`, `0x358CDCFD`) and Ask for
/// Transmission. Wheel Options is left out, the Vita having no wheel, so
/// Feedback follows Leaderboard; the pause has it after Camera
/// (`0x4C4740`).
pub const PLAYER_FRONT_END: &[Entry] = &[
    Entry::Setting(Key::Transmission),
    Entry::Setting(Key::StabilityControl),
    Entry::Setting(Key::CameraView),
    Entry::Setting(Key::Gauges),
    Entry::Setting(Key::RacePosition),
    Entry::Setting(Key::LapInfo),
    Entry::Setting(Key::SplitTime),
    Entry::Setting(Key::Score),
    Entry::Setting(Key::Leaderboard),
    Entry::Setting(Key::Feedback),
    Entry::Setting(Key::AskForTransmission),
];

/// The race the pause is over, as the pause's Player and Camera read it
/// (`0x4C4740`, `0x502540`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RaceRows {
    /// A drag race or the drag test run (`0x89E7D8`, `0x890108`): no
    /// Transmission row.
    pub drag: bool,
    /// One of the tuning's test runs (`0x89E7E6`, set by `0x526970`): no
    /// Race Position, Lap Info, Split Time or Leaderboard.
    pub test_run: bool,
    /// A drift race, a drift test run or a downhill drift's track
    /// (`0x89E7D9`, `0x890104`, events `0x104E` to `0x1053`): Camera's
    /// cycle reaches Super Far.
    pub super_far: bool,
}

impl RaceRows {
    /// The pause's Player page for this race (`0x4C4740`).
    pub fn player(self) -> &'static [Entry] {
        match (self.drag, self.test_run) {
            (false, false) => Page::Player.entries(),
            (true, false) => &PLAYER_DRAG,
            (false, true) => &PLAYER_TEST_RUN,
            (true, true) => &PLAYER_DRAG_TEST_RUN,
        }
    }
}

/// The pause's Player in a drag (`0x4C4740`: Transmission only where
/// `0x89E7D8` and `0x890108` are clear).
const PLAYER_DRAG: [Entry; 9] = [
    Entry::Setting(Key::StabilityControl),
    Entry::Setting(Key::CameraView),
    Entry::Setting(Key::Feedback),
    Entry::Setting(Key::Gauges),
    Entry::Setting(Key::RacePosition),
    Entry::Setting(Key::LapInfo),
    Entry::Setting(Key::SplitTime),
    Entry::Setting(Key::Leaderboard),
    Entry::Setting(Key::Score),
];

/// The pause's Player in a tuning test run (`0x4C4740`: the race HUD's
/// four only where `0x89E7E6` is clear).
const PLAYER_TEST_RUN: [Entry; 6] = [
    Entry::Setting(Key::Transmission),
    Entry::Setting(Key::StabilityControl),
    Entry::Setting(Key::CameraView),
    Entry::Setting(Key::Feedback),
    Entry::Setting(Key::Gauges),
    Entry::Setting(Key::Score),
];

/// The pause's Player in the drag test run: neither.
const PLAYER_DRAG_TEST_RUN: [Entry; 5] = [
    Entry::Setting(Key::StabilityControl),
    Entry::Setting(Key::CameraView),
    Entry::Setting(Key::Feedback),
    Entry::Setting(Key::Gauges),
    Entry::Setting(Key::Score),
];

/// Options > Audio as the main menu shows it: the pause's seven sliders,
/// then Audio Mode (`0x4B6E60`'s row 8), then the EA Trax order (ours).
pub const AUDIO_FRONT_END: &[Entry] = &[
    Entry::Setting(Key::MasterVolume),
    Entry::Setting(Key::MenuMusicVolume),
    Entry::Setting(Key::GameMusicVolume),
    Entry::Setting(Key::SpeechVolume),
    Entry::Setting(Key::EffectsVolume),
    Entry::Setting(Key::TireVolume),
    Entry::Setting(Key::EngineVolume),
    Entry::Setting(Key::AudioMode),
    Entry::Setting(Key::MusicOrder),
];

/// The crib's Change Parts (`0x552CC0(1, ...)`): `UI_ChooseCustomizeCategory`
/// in the career's garage (`0x520D60` with `0x83898C` 1): Body (its icon
/// `SHOP_ICON_BODY`), Performance (`SHOP_ICON_PERFORMANCE`) and Car
/// Specialties (`SHOP_ICON_INTERIORS`); no Paint / Vinyls (left out in mode
/// 1), no Performance Tuning (modes 2 to 4 only), no Car Select (the crib's
/// own row).
pub const CAR_SHOP: &[Entry] = &[
    Entry::Open(Page::BodyShop),
    Entry::Open(Page::Performance),
    Entry::Open(Page::Specialties),
];

/// A Free Run's pause menu (`0x4C2900` outside the career, session 2):
/// Return to Free Run, Options, Replay (greyed, as free roam's) and Quit
/// to Main Menu. No World Map (the career's free roam's, `0x500B60`) and
/// no Garage (the port's crib row; the original's flag for it has no
/// writer).
pub const FREE_RUN_ROOT: &[Entry] = &[
    Entry::Resume,
    Entry::Open(Page::Options),
    Entry::Replay,
    Entry::Exit,
];

/// Options > Gameplay in a Free Run: the page's rows less Career Difficulty
/// (`0x4C38F0` adds it in the career alone) and Save Game Now (the
/// career's save).
pub const GAMEPLAY_FREE_RUN: &[Entry] = &[
    Entry::Setting(Key::JumpCamera),
    Entry::Setting(Key::RearviewMirror),
    Entry::Setting(Key::SpeedUnits),
    Entry::Setting(Key::MapMode),
    Entry::Setting(Key::RaceMapMode),
    Entry::Setting(Key::SaveMode),
    Entry::Setting(Key::WeightTransfer),
];

/// The main menu's Customize (`my_cars`): `UI_ChooseCustomizeCategory` in
/// the front end's garage (`0x520D60` with `0x83898C` 2 or 3).
pub const CUSTOMIZE_SHOP: &[Entry] = &[
    Entry::Open(Page::BodyShop),
    Entry::Open(Page::Performance),
    Entry::Open(Page::GraphicsShop),
    Entry::Open(Page::Specialties),
    Entry::Open(Page::TuneModes),
];

impl Default for Menu {
    fn default() -> Self {
        Self::new()
    }
}

impl Menu {
    pub fn new() -> Self {
        Menu {
            page: Page::Root,
            selected: [0; PAGE_COUNT],
            tune_from: Page::Garage,
            back_to: None,
            car_shop: false,
            front_end: false,
            customize: false,
            free_run: false,
            vibration: false,
            race: RaceRows::default(),
            save_at_open: None,
            list_holds: false,
            greyed_end: None,
            list_greyed: None,
            profile_named: true,
        }
    }

    /// Whether a profile is named (`0x502FE0`), each frame before the
    /// buttons: Save steps past Autosave without one (`0x49B170`).
    pub fn set_profile_named(&mut self, named: bool) {
        self.profile_named = named;
    }

    /// The race the pause is over, each frame before the buttons
    /// ([`RaceRows`]): the pause's Player leaves out what `0x4C4740`
    /// leaves out, and Camera offers Super Far only where `0x502540`
    /// cycles to it.
    pub fn set_race(&mut self, race: RaceRows) {
        self.race = race;
    }

    /// Whether the list showing stops at its ends (the neon overlay's,
    /// [`Menu::holds_at_ends`]), each frame before the buttons.
    pub fn set_list_holds(&mut self, holds: bool) {
        self.list_holds = holds;
    }

    /// Whether UP and DOWN stop at a page's ends, as the original's screens
    /// that step by `0x5390E0` or `0x5437C0` do, where the port's other
    /// pages wrap:
    ///
    /// - a page of settings, the original's widget menu (`0x556020`, the
    ///   options pages): `0x5390E0` steps over inactive widgets (`+0x28`)
    ///   to the first or the last and no further, DOWN at the last going
    ///   to the menu's `+0x68` button, which the port's pages have none of;
    /// - the rims browser's list (`UI_Rims_Browser`, `0x567A50`: PAD_UP and
    ///   PAD_DOWN to `0x55F740`, stepping by `0x495900` and `0x4958F0`,
    ///   which are `0x5437C0(-1)` and `(1)`, holding at the ends);
    /// - the spinners' list (`UI_ChooseSpinner`, `0x569670`: PAD_UP and
    ///   PAD_DOWN to `0x561140`, the same two steps);
    /// - the neon overlay's list (`UI_NeonPartsOverlay`, `0x55CAC0`, the
    ///   same `0x5437C0`), as its caller says ([`Menu::set_list_holds`]);
    /// - the parts browser (`UI_GenericParts_Browser`, handler `0x566490`):
    ///   its slots' row (`0x54F9F0`, the Body shop's slots, the carbon
    ///   items and the vinyl categories built by `0x54FAE0`) and a slot's
    ///   parts (`0x55EBA0` on PAD_UP and PAD_DOWN, the Body shop's parts
    ///   and one category's vinyls), both by `0x495900` and `0x4958F0`,
    ///   their sounds only short of an end (`0x4AEB90`, `0x4AEBC0`);
    /// - the Car Specialties shop's parts (`UI_IcePartsOverlay`, `0x568D30`
    ///   to `0x560920`, its sounds only short of an end too; the neon
    ///   overlay's above, the gauges' `UI_CustomHUDOverlay` `0x55D660`), so
    ///   every row of the page;
    /// - the decals for one position (`UI_DecalsOverlay`, `0x56B960` to
    ///   `0x560100`);
    /// - the icon scrollers (`0x543D40`, built by `0x552330`): the pause's
    ///   root and a race's (`UI_Pause`), the pause's Options
    ///   (`UI_PauseOptionsMain`), the crib and its View Rewards
    ///   (`UI_CareerCrib`, `UI_CribRewardOptionsMain`, `UI_MagazineSelect`,
    ///   `UI_RewardsSponsor`), the shops' rows (`UI_ChoosePerformanceCategory`,
    ///   `_Package`, `UI_ChooseRimBrand`, `UI_ChoosePaintCategory`,
    ///   `UI_Paint`'s areas, `UI_ChooseVinylLayer`, `UI_DecalMain`,
    ///   `UI_ICEMAIN` and its trunk modes, `UI_CustomNeonMain`,
    ///   `UI_ChooseUniquePart`) and the tuning's (`UI_PerformanceDyno_MAIN`,
    ///   `UI_PerformanceTuning_Setting`, `_Master`). Their list's wrap flag
    ///   (`+0x78`) is the 0 `0x543A90` passes `0x543840` (`0x5438A3`), and
    ///   no constructor sets it, so `0x527750` and `0x527730` step by
    ///   `0x51F9F0`, which holds. Drawn as icons, `main.rs` already passes
    ///   no press past an end; this is their list drawn instead;
    /// - the car lot (`UI_CareerCarLot`, `0x4AFFA0`: held at the first
    ///   and the last car, `0x4B0024`), drawn as a list where its package
    ///   was not read;
    /// - the widget menus that are lists, the performance parts
    ///   (`UI_BuyPerformanceParts`, `0x569CC0`) and the tuning's sliders
    ///   (`UI_PerformanceTuning_Sliders`, `0x55AC10`), both `0x552780`'s,
    ///   stepping by `0x5390E0`.
    pub fn holds_at_ends(&self, page: Page) -> bool {
        matches!(
            page,
            Page::Rims
                | Page::Spinners
                | Page::BodyShop
                | Page::BodyParts
                | Page::VinylCategories
                | Page::Vinyls
                | Page::SpecialtyParts
                | Page::Decals
                | Page::TestItem
                | Page::Root
                | Page::RaceMenu
                | Page::Options
                | Page::Garage
                | Page::Crib
                | Page::RewardOptions
                | Page::RewardGallery
                | Page::RewardSponsors
                | Page::Performance
                | Page::PerfPackage
                | Page::PerfParts
                | Page::RimBrands
                | Page::GraphicsShop
                | Page::PaintAreas
                | Page::VinylLayers
                | Page::DecalZones
                | Page::Specialties
                | Page::Neon
                | Page::TrunkAudio
                | Page::TrunkSlots
                | Page::UniqueChoice
                | Page::TuneModes
                | Page::TuneMain
                | Page::TuneCategories
                | Page::TuneSliders
                | Page::CarSelect
        ) || (page.is_list() && self.list_holds)
            || (!page.is_list()
                && self
                    .entries(page)
                    .iter()
                    .any(|entry| matches!(entry, Entry::Setting(_))))
    }

    /// What leaving Gameplay now asks ([`SaveAsk`]): the pause's by BACK
    /// or START (`0x4A7F70`), the main menu's by BACK (`0x49C690`, its
    /// flags kept by `0x4B7310` at `+0x14F` and `+0x150`).
    pub fn save_ask(&self, settings: &Settings) -> Option<SaveAsk> {
        if self.page != Page::Gameplay {
            return None;
        }
        let at_open = self.save_at_open?;
        SaveAsk::on_leaving(f32::from(at_open), settings.get(Key::SaveMode))
    }

    /// The question's Yes ([`Outcome::AskSave`]): Gameplay left as BACK
    /// leaves it, Save as it stands.
    pub fn confirm_back(&mut self, settings: &mut Settings) -> Outcome {
        self.save_at_open = Some(settings.get(Key::SaveMode).round() as u8);
        let back = Buttons {
            back: true,
            ..Buttons::default()
        };
        self.handle(back, settings, 0)
    }

    /// Whether a connected controller can vibrate (`pad_ports::vibrates`),
    /// each frame before the buttons: a controller let go while the cursor
    /// is on Feedback moves it on to the next row it can take.
    pub fn set_vibration(&mut self, vibration: bool) {
        self.vibration = vibration;
        let page = self.page;
        if page.is_list() {
            return;
        }
        let entries = self.entries(page);
        let held = self.greyed_end;
        let slot = &mut self.selected[page.index()];
        if held != Some((page, *slot))
            && entries
                .get(*slot)
                .is_some_and(|&e| greyed_entry(e, vibration))
        {
            let rows = entries.len();
            if let Some(at) = (1..rows)
                .map(|k| (*slot + k) % rows)
                .find(|&at| !greyed_entry(entries[at], vibration))
            {
                *slot = at;
            }
        }
    }

    /// A row shown greyed and passed over ([`greyed_entry`]).
    pub fn greyed(&self, entry: Entry) -> bool {
        greyed_entry(entry, self.vibration)
    }

    /// The greyed rows of list page `page`, as its caller builds the list
    /// (a race's pause, `race_pause::greyed`): shown, passed over by the
    /// cursor and taking no Accept, as a page's greyed entries are. Kept
    /// for that page until set again.
    pub fn set_list_greyed(&mut self, page: Page, greyed: Vec<bool>) {
        self.list_greyed = Some((page, greyed));
    }

    /// Whether row `at` of `page` is greyed: a list's as
    /// [`Menu::set_list_greyed`] left it, another page's by its entry.
    pub fn row_greyed(&self, page: Page, at: usize) -> bool {
        if page.is_list() {
            self.list_greyed
                .as_ref()
                .is_some_and(|(of, rows)| *of == page && rows.get(at).copied().unwrap_or(false))
        } else {
            self.entries(page)
                .get(at)
                .is_some_and(|&entry| self.greyed(entry))
        }
    }

    /// [`Menu::row_greyed`] for each of `page`'s `rows` (a list's length is
    /// its caller's): what a tap and the greyed look read.
    pub fn greyed_rows(&self, page: Page, rows: usize) -> Vec<bool> {
        (0..rows).map(|at| self.row_greyed(page, at)).collect()
    }

    /// The menu of a Free Run (`free_run`).
    pub fn free_run() -> Self {
        Menu {
            free_run: true,
            ..Menu::new()
        }
    }

    /// Whether this is a Free Run's menu.
    pub fn is_free_run(&self) -> bool {
        self.free_run
    }

    /// The menu of a Customize run (`my_cars`).
    pub fn customize() -> Self {
        Menu {
            customize: true,
            ..Menu::new()
        }
    }

    /// Whether this is a Customize run's menu.
    pub fn is_customize(&self) -> bool {
        self.customize
    }

    /// The menu of the boot's front end's settings pages.
    pub fn front_end() -> Self {
        Menu {
            front_end: true,
            ..Menu::new()
        }
    }

    /// A page's rows: its own, or [`CAR_SHOP`] for the Garage the crib's
    /// Change Parts opened.
    pub fn entries(&self, page: Page) -> &'static [Entry] {
        if self.customize && page == Page::Garage {
            CUSTOMIZE_SHOP
        } else if self.car_shop && page == Page::Garage {
            CAR_SHOP
        } else if self.front_end && page == Page::Gameplay {
            GAMEPLAY_FRONT_END
        } else if self.front_end && page == Page::Player {
            PLAYER_FRONT_END
        } else if self.front_end && page == Page::Audio {
            AUDIO_FRONT_END
        } else if page == Page::Player {
            self.race.player()
        } else if self.free_run && page == Page::Root {
            FREE_RUN_ROOT
        } else if self.free_run && page == Page::Gameplay {
            GAMEPLAY_FREE_RUN
        } else {
            page.entries()
        }
    }

    /// The Garage as the crib's Change Parts (`CAR_SHOP`), once opened.
    pub fn set_car_shop(&mut self) {
        self.car_shop = true;
    }

    /// Whether the Garage is the crib's Change Parts.
    pub fn car_shop(&self) -> bool {
        self.car_shop
    }

    pub fn page(&self) -> Page {
        self.page
    }

    /// The selected row of the page showing.
    pub fn selected(&self) -> usize {
        self.selected[self.page.index()]
    }

    /// The row a page keeps selected.
    pub fn selected_on(&self, page: Page) -> usize {
        self.selected[page.index()]
    }

    /// Opens at the root, each page keeping its selection.
    pub fn open_root(&mut self) {
        self.page = Page::Root;
        self.back_to = None;
        self.car_shop = false;
    }

    /// Opens straight onto `page`: a shop's door opens its own page.
    pub fn open_at(&mut self, page: Page) {
        self.page = page;
        self.back_to = None;
        self.car_shop = false;
    }

    /// Opens `page` as the menu's own rows do, keeping where BACK returns.
    #[cfg(test)]
    fn open_page_keeping_back(&mut self, page: Page) {
        self.page = page;
    }

    /// BACK on `from` returns to `to` (once), not to `from`'s parent: the
    /// crib's rows open pages whose parent is another.
    pub fn set_back(&mut self, from: Page, to: Page) {
        self.back_to = Some((from, to));
    }

    /// Where BACK on `page` returns when [`Menu::set_back`] set it: the
    /// crib for the pages its rows opened.
    pub fn goes_back_to(&self, page: Page) -> Option<Page> {
        self.back_to
            .and_then(|(from, to)| (from == page && self.page == page).then_some(to))
    }

    /// The page Performance Tuning goes back to.
    pub fn set_tune_from(&mut self, page: Page) {
        self.tune_from = page;
    }

    pub fn tune_from(&self) -> Page {
        self.tune_from
    }

    /// Selects `index` on a list page, for a list that starts somewhere
    /// other than its top (the car in use).
    pub fn select(&mut self, page: Page, index: usize) {
        self.selected[page.index()] = index;
    }

    /// Rows on the page showing; a list's length is `main.rs`'s.
    pub fn row_count(&self, list_len: usize) -> usize {
        if self.page.is_list() {
            list_len
        } else {
            self.entries(self.page).len()
        }
    }

    /// The selected entry of a page that is not a list.
    pub fn selected_entry(&self) -> Option<Entry> {
        self.entries(self.page).get(self.selected()).copied()
    }

    /// The setting row a press finds focused, as a widget menu finds its
    /// widget (`0x556020`'s `+0x54`): none on a list, a greyed row
    /// (inactive, `+0x28`) or a row that is not a setting.
    pub fn focused_setting(&self) -> Option<Key> {
        match self.selected_entry() {
            Some(Entry::Setting(key))
                if !self.page.is_list() && !self.greyed(Entry::Setting(key)) =>
            {
                Some(key)
            }
            _ => None,
        }
    }

    /// One frame's buttons. `list_len` is the length of the list showing,
    /// when the page is one.
    pub fn handle(
        &mut self,
        buttons: Buttons,
        settings: &mut Settings,
        list_len: usize,
    ) -> Outcome {
        let page = self.page;
        // Save as Gameplay opened with (`0x4C38F0`'s `+0x159`, `+0x15A`).
        if page != Page::Gameplay {
            self.save_at_open = None;
        } else if self.save_at_open.is_none() {
            self.save_at_open = Some(settings.get(Key::SaveMode).round() as u8);
        }
        if buttons.back {
            if let Some(ask) = self.save_ask(settings) {
                return Outcome::AskSave(ask);
            }
        }
        if buttons.back {
            // The pause's root resumes on CIRCLE as on START (`UI_Pause`'s
            // `0x4C2170` runs both to `0x5F4240(1)`), a race's menu with
            // it; the race's prompt closes on it, Decline (`PAD_BACK`,
            // `0x911AB364`); and the Cheats page, which free roam's chord
            // opens on its own (ours).
            if matches!(
                page,
                Page::Root | Page::RaceMenu | Page::RacePrompt | Page::Cheats
            ) {
                return Outcome::Resume;
            }
            if page == Page::Garage {
                self.car_shop = false;
            }
            self.page = match self.back_to {
                Some((from, to)) if from == page => {
                    self.back_to = None;
                    to
                }
                _ if page == Page::TuneModes => self.tune_from,
                _ => page.parent(),
            };
            return Outcome::Opened(self.page);
        }
        let rows = self.row_count(list_len);
        let holds = self.holds_at_ends(page);
        // A greyed row is passed over and never acts (`greyed_entry`, a
        // list's [`Menu::set_list_greyed`]).
        let entries = self.entries(page);
        let vibration = self.vibration;
        let list_greyed = match &self.list_greyed {
            Some((of, rows)) if *of == page => rows.as_slice(),
            _ => &[],
        };
        let open = |at: usize| {
            if page.is_list() {
                !list_greyed.get(at).copied().unwrap_or(false)
            } else {
                !entries.get(at).is_some_and(|&e| greyed_entry(e, vibration))
            }
        };
        let held = self.greyed_end.take();
        let slot = &mut self.selected[page.index()];
        if rows == 0 {
            *slot = 0;
            return Outcome::Nothing;
        }
        *slot = (*slot).min(rows - 1);
        // On a greyed row (a page opened onto it before `set_vibration`
        // moved it): to the next row, a press there taken by none. Not the
        // greyed end a held step stopped on, which stays.
        if held == Some((page, *slot)) && !open(*slot) {
            self.greyed_end = held;
        } else if !open(*slot) {
            if let Some(at) = (1..rows).map(|k| (*slot + k) % rows).find(|&at| open(at)) {
                *slot = at;
                if !(buttons.up || buttons.down) {
                    return Outcome::Nothing;
                }
            }
        }
        if buttons.up || buttons.down {
            if holds {
                // To the next open row that way, none past the end: held
                // there, nothing moved ([`Menu::holds_at_ends`]). With no
                // open row that way the step still goes on to the end row,
                // greyed or not, and stops on it (`0x5390E0`'s loop ends on
                // a live widget or the list's tail or head; the focus then
                // takes no LEFT, RIGHT or Accept, `0x556020`).
                return match held_step(*slot, rows, buttons.up, &open) {
                    Some(at) => {
                        *slot = at;
                        self.greyed_end = (!open(at)).then_some((page, at));
                        Outcome::Moved
                    }
                    None => {
                        self.greyed_end = held;
                        Outcome::Nothing
                    }
                };
            }
            let mut at = *slot;
            for _ in 0..rows {
                at = if buttons.up {
                    at.checked_sub(1).unwrap_or(rows - 1)
                } else {
                    (at + 1) % rows
                };
                if open(at) {
                    break;
                }
            }
            *slot = at;
            return Outcome::Moved;
        }
        let index = *slot;
        if !open(index) {
            return Outcome::Nothing;
        }
        if page.is_list() {
            return if buttons.cross {
                Outcome::Picked { page, index }
            } else if buttons.square {
                Outcome::Marked { page, index }
            } else {
                Outcome::Nothing
            };
        }
        if buttons.square {
            let mut any = false;
            for entry in entries.iter().filter(|&&e| !greyed_entry(e, vibration)) {
                if let Entry::Setting(key) = *entry {
                    any |= !settings.is_default(key);
                    settings.reset(key);
                }
            }
            return if any {
                Outcome::PageReset(page)
            } else {
                Outcome::Nothing
            };
        }
        let direction = i32::from(buttons.right) - i32::from(buttons.left);
        match entries[index] {
            Entry::Open(child) if buttons.cross => {
                self.page = child;
                Outcome::Opened(child)
            }
            Entry::Exit if buttons.cross => Outcome::Exit,
            Entry::Resume if buttons.cross => Outcome::Resume,
            Entry::SaveNow if buttons.cross => Outcome::SaveNow,
            Entry::NewCareer if buttons.cross => Outcome::NewCareer,
            Entry::Setting(key) => {
                let old = settings.get(key);
                let new = match key.spec().kind {
                    Kind::Toggle if buttons.cross || direction != 0 => settings.adjust(key, 1),
                    Kind::Slider { .. } | Kind::Choice { .. } if buttons.cross => {
                        settings.reset(key)
                    }
                    // Save past Autosave without a profile named
                    // (`0x49B170`).
                    Kind::Choice { .. } if key == Key::SaveMode && direction != 0 => {
                        let to =
                            crate::options_canon::save_step(old, direction, self.profile_named);
                        settings.set(key, to)
                    }
                    Kind::Slider { .. } | Kind::Choice { .. } if direction != 0 => {
                        let new = settings.adjust(key, direction);
                        // Super Far only where the original's cycle reaches
                        // it (`0x502540`): on past it elsewhere, and never
                        // on the main menu's (`0x4B7CD0` cycles 0 to 3).
                        let super_far = self.race.super_far && !self.front_end;
                        if key == Key::CameraView
                            && (new - CAMERA_SUPER_FAR).abs() < SAME
                            && !super_far
                        {
                            settings.adjust(key, direction)
                        } else {
                            new
                        }
                    }
                    _ => return Outcome::Nothing,
                };
                if (new - old).abs() > SAME {
                    Outcome::Changed { key, old, new }
                } else {
                    Outcome::Nothing
                }
            }
            _ => Outcome::Nothing,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The main menu's Player and Audio are the pause's rows and its own:
    /// Ask for Transmission, Audio Mode.
    #[test]
    fn the_front_ends_player_and_audio_add_their_own_rows() {
        let menu = Menu::front_end();
        for (page, own) in [
            (Page::Player, Key::AskForTransmission),
            (Page::Audio, Key::AudioMode),
        ] {
            let mut front: Vec<Entry> = menu.entries(page).to_vec();
            let mut pause: Vec<Entry> = page.entries().to_vec();
            pause.push(Entry::Setting(own));
            let key = |entry: &Entry| format!("{entry:?}");
            front.sort_by_key(key);
            pause.sort_by_key(key);
            assert_eq!(front, pause, "{page:?}");
            assert!(FRONT_END_ONLY.contains(&own));
        }
        // The pause's Player keeps Score last and Feedback after Camera
        // (`0x4C4740`); the main menu's puts Score before Leaderboard and
        // Feedback after it, where Wheel Options stood (`0x4B7CD0`).
        assert_eq!(
            Page::Player.entries().last(),
            Some(&Entry::Setting(Key::Score))
        );
        assert_eq!(Page::Player.entries()[3], Entry::Setting(Key::Feedback));
        assert_eq!(
            &PLAYER_FRONT_END[7..],
            &[
                Entry::Setting(Key::Score),
                Entry::Setting(Key::Leaderboard),
                Entry::Setting(Key::Feedback),
                Entry::Setting(Key::AskForTransmission),
            ]
        );
    }

    /// The front end's Gameplay is the page's rows less Save Game Now, in
    /// the main menu's own order (`0x4B7310`), Language (ours) last; the
    /// pause's in `0x4C38F0`'s, Save Game Now (ours) last.
    #[test]
    fn the_front_ends_gameplay_has_no_save_now() {
        use Entry::Setting;
        let menu = Menu::front_end();
        assert_eq!(
            menu.entries(Page::Gameplay),
            [
                Setting(Key::JumpCamera),
                Setting(Key::RearviewMirror),
                Setting(Key::SpeedUnits),
                Setting(Key::CareerDifficulty),
                Setting(Key::MapMode),
                Setting(Key::RaceMapMode),
                Setting(Key::SaveMode),
                Setting(Key::WeightTransfer),
                Setting(Key::Language),
            ]
        );
        assert_eq!(
            Page::Gameplay.entries(),
            [
                Setting(Key::CareerDifficulty),
                Setting(Key::JumpCamera),
                Setting(Key::RearviewMirror),
                Setting(Key::SpeedUnits),
                Setting(Key::MapMode),
                Setting(Key::RaceMapMode),
                Setting(Key::SaveMode),
                Setting(Key::WeightTransfer),
                Entry::SaveNow,
            ]
        );
        let mut want: Vec<Entry> = Page::Gameplay
            .entries()
            .iter()
            .copied()
            .filter(|entry| *entry != Entry::SaveNow)
            .chain([Entry::Setting(Key::Language)])
            .collect();
        let mut have = menu.entries(Page::Gameplay).to_vec();
        let order = |entry: &Entry| format!("{entry:?}");
        want.sort_by_key(order);
        have.sort_by_key(order);
        assert_eq!(have, want, "the same rows");
        assert!(Menu::new()
            .entries(Page::Gameplay)
            .contains(&Entry::SaveNow));
        // The language only where the text and fonts are loaded again.
        assert!(!Menu::new()
            .entries(Page::Gameplay)
            .contains(&Entry::Setting(Key::Language)));
    }

    /// Options > Display: the original's rows in `0x4B6510`'s order, then
    /// ours (every one of them ours, and none before).
    #[test]
    fn the_display_page_is_in_the_originals_order() {
        use Entry::Setting;
        assert_eq!(
            Page::Display.entries(),
            [
                Setting(Key::CarShadow),
                Setting(Key::CarHeadlight),
                Setting(Key::Crowd),
                Setting(Key::WorldDetail),
                Setting(Key::LightTrails),
                Setting(Key::LampGlow),
                Setting(Key::ParticleSystem),
                Setting(Key::MotionBlur),
                Setting(Key::DepthOfField),
                Setting(Key::RainTint),
                Setting(Key::HorizonFog),
                Setting(Key::OverBright),
                Setting(Key::EnhancedContrast),
                Setting(Key::RainSplatter),
                Setting(Key::ViewDistance),
                Setting(Key::AntiAliasing),
                Setting(Key::KeepAwake),
            ]
        );
        let ours: Vec<bool> = Page::Display
            .entries()
            .iter()
            .map(|entry| match entry {
                Setting(key) => key.spec().source == Source::Ours,
                _ => true,
            })
            .collect();
        let first = ours.iter().position(|&o| o).unwrap();
        assert!(
            ours[first..].iter().all(|&o| o),
            "ours after the original's"
        );
    }

    /// A new language sets the speedometer's units as the original's
    /// switch does (`0x512360`): KM/H but in English, as the default.
    #[test]
    fn a_new_language_sets_the_units() {
        use crate::language::Language;
        let mut settings = Settings::new();
        assert_eq!(Key::Language.spec().source, Source::Ours);
        settings.set(Key::Language, Language::German.choice().unwrap() as f32);
        assert_eq!(settings.follow_language(), Language::German);
        assert!(settings.on(Key::SpeedUnits) && settings.is_default(Key::SpeedUnits));
        assert_eq!(settings.format(Key::Language), "GERMAN");
        settings.adjust(Key::Language, -1);
        settings.adjust(Key::Language, -1);
        settings.adjust(Key::Language, -1);
        assert_eq!(settings.follow_language(), Language::English);
        assert!(!settings.on(Key::SpeedUnits) && settings.is_default(Key::SpeedUnits));
        settings.adjust(Key::Language, -1);
        assert_eq!(settings.language(), Language::English);
        settings.set(Key::Language, 99.0);
        assert_eq!(settings.language(), Language::Korean);
    }

    /// Free roam's Replay (`0x4C2900`'s row before Quit, greyed): in the
    /// career's root and a Free Run's, shown, passed over both ways and
    /// never taken; Quit after it opens its question.
    #[test]
    fn free_roam_s_replay_is_greyed() {
        let down = buttons(|b| b.down = true);
        let up = buttons(|b| b.up = true);
        let cross = buttons(|b| b.cross = true);
        for mut menu in [Menu::new(), Menu::free_run()] {
            let mut settings = Settings::default();
            menu.open_root();
            let rows = menu.entries(Page::Root);
            let replay = rows.iter().position(|&e| e == Entry::Replay).unwrap();
            assert_eq!(rows[replay - 1], Entry::Open(Page::Options));
            assert_eq!(rows[replay + 1..], [Entry::Exit]);
            assert!(menu.greyed(Entry::Replay));
            let count = rows.len();
            menu.select(Page::Root, replay - 1);
            assert_eq!(menu.handle(down, &mut settings, count), Outcome::Moved);
            assert_eq!(menu.selected(), replay + 1);
            assert_eq!(menu.handle(cross, &mut settings, count), Outcome::Exit);
            assert_eq!(menu.handle(up, &mut settings, count), Outcome::Moved);
            assert_eq!(menu.selected(), replay - 1);
            // Opened onto it, the cursor goes on to Quit, and takes nothing.
            menu.select(Page::Root, replay);
            assert_eq!(menu.handle(cross, &mut settings, count), Outcome::Nothing);
            assert_eq!(menu.selected(), replay + 1);
        }
    }

    /// A list page's greyed rows (`set_list_greyed`), a race's pause with
    /// its Replay greyed (`0x4C2640`, nothing recorded): shown, passed over
    /// both ways by the held steps, never taken, opened onto moving on;
    /// another list page and the same page live again untouched.
    #[test]
    fn a_list_s_greyed_rows_are_passed_over() {
        let down = buttons(|b| b.down = true);
        let up = buttons(|b| b.up = true);
        let cross = buttons(|b| b.cross = true);
        let mut settings = Settings::default();
        let mut menu = Menu::new();
        menu.open_at(Page::RaceMenu);
        // Resume Race, Restart, Return to Explore Mode, Options, Replay,
        // Quit to Main Menu.
        let count = 6;
        let replay = 4;
        let mut greyed = vec![false; count];
        greyed[replay] = true;
        menu.set_list_greyed(Page::RaceMenu, greyed.clone());
        assert_eq!(menu.greyed_rows(Page::RaceMenu, count), greyed);
        assert!(menu.row_greyed(Page::RaceMenu, replay));
        assert!(!menu.row_greyed(Page::Races, replay));
        menu.select(Page::RaceMenu, replay - 1);
        assert_eq!(menu.handle(down, &mut settings, count), Outcome::Moved);
        assert_eq!(menu.selected(), replay + 1);
        assert_eq!(menu.handle(down, &mut settings, count), Outcome::Nothing);
        assert_eq!(menu.handle(up, &mut settings, count), Outcome::Moved);
        assert_eq!(menu.selected(), replay - 1);
        assert_eq!(
            menu.handle(cross, &mut settings, count),
            Outcome::Picked {
                page: Page::RaceMenu,
                index: replay - 1
            }
        );
        // Opened onto it (back from Options), on to Quit, nothing taken.
        menu.select(Page::RaceMenu, replay);
        assert_eq!(menu.handle(cross, &mut settings, count), Outcome::Nothing);
        assert_eq!(menu.selected(), replay + 1);
        // Live again: the cursor stops on it and Accept takes it.
        menu.set_list_greyed(Page::RaceMenu, vec![false; count]);
        menu.select(Page::RaceMenu, replay - 1);
        assert_eq!(menu.handle(down, &mut settings, count), Outcome::Moved);
        assert_eq!(menu.selected(), replay);
        assert_eq!(
            menu.handle(cross, &mut settings, count),
            Outcome::Picked {
                page: Page::RaceMenu,
                index: replay
            }
        );
        // Another list keeps every row.
        menu.set_list_greyed(Page::RaceMenu, greyed);
        menu.open_at(Page::Races);
        menu.select(Page::Races, replay);
        assert_eq!(
            menu.handle(cross, &mut settings, count),
            Outcome::Picked {
                page: Page::Races,
                index: replay
            }
        );
    }

    /// A Free Run's pause menu: Return to Free Run, Options, Replay
    /// (greyed) and Quit to Main Menu; its Gameplay the page's rows less
    /// Career Difficulty and Save Game Now; every other page its own.
    #[test]
    fn a_free_runs_menu_is_its_own() {
        let mut menu = Menu::free_run();
        assert!(menu.is_free_run() && !Menu::new().is_free_run());
        assert_eq!(
            menu.entries(Page::Root),
            [
                Entry::Resume,
                Entry::Open(Page::Options),
                Entry::Replay,
                Entry::Exit
            ]
        );
        let want: Vec<Entry> = Page::Gameplay
            .entries()
            .iter()
            .copied()
            .filter(|entry| {
                !matches!(
                    entry,
                    Entry::SaveNow | Entry::Setting(Key::CareerDifficulty)
                )
            })
            .collect();
        assert_eq!(menu.entries(Page::Gameplay), want.as_slice());
        assert_eq!(menu.entries(Page::Audio), Page::Audio.entries());
        // DOWN to Options and in, back, DOWN to Quit to Main Menu: the Free
        // Run's own rows, not the career's.
        let mut settings = Settings::default();
        let press = |down: bool, cross: bool, back: bool| Buttons {
            down,
            cross,
            back,
            ..Buttons::default()
        };
        assert_eq!(
            menu.handle(press(true, false, false), &mut settings, 0),
            Outcome::Moved
        );
        assert_eq!(
            menu.handle(press(false, true, false), &mut settings, 0),
            Outcome::Opened(Page::Options)
        );
        assert_eq!(
            menu.handle(press(false, false, true), &mut settings, 0),
            Outcome::Opened(Page::Root)
        );
        menu.handle(press(true, false, false), &mut settings, 0);
        assert_eq!(
            menu.handle(press(false, true, false), &mut settings, 0),
            Outcome::Exit
        );
    }

    /// Options > Audio is the original's seven sliders in their order, each
    /// at its default in steps of 0.05 (N70's MainAudio rows), and the
    /// options' block MasterVol reads is the original's at a fresh start.
    #[test]
    fn the_audio_page_is_the_originals() {
        let sliders: Vec<Key> = Page::Audio
            .entries()
            .iter()
            .filter_map(|entry| match entry {
                Entry::Setting(key) if *key != Key::MusicOrder => Some(*key),
                _ => None,
            })
            .collect();
        let settings = Settings::new();
        assert_eq!(settings.volumes(), [1.0, 1.0, 0.7, 1.0, 1.0, 1.0, 1.0]);
        for key in &sliders {
            let spec = key.spec();
            let Kind::Slider {
                min,
                max,
                step: Step::Add(step),
                ..
            } = spec.kind
            else {
                panic!("{key:?} is not a slider");
            };
            assert_eq!((min, max, step), (0.0, 100.0, 5.0), "{key:?}");
            assert!(matches!(spec.source, Source::Canon), "{key:?}");
        }
    }

    /// The swatch grid moves as the original's: across wraps within the row,
    /// up and down keep the column and wrap, over the 60 gloss paints and the
    /// 30 pearls, twenty to a row.
    #[test]
    fn the_swatch_grid_moves_as_the_originals() {
        use GridStep::{Down, Left, Right, Up};
        assert_eq!(grid_step(5, 60, 20, Right), 6);
        assert_eq!(grid_step(19, 60, 20, Right), 0);
        assert_eq!(grid_step(0, 60, 20, Left), 19);
        assert_eq!(grid_step(40, 60, 20, Left), 59);
        assert_eq!(grid_step(59, 60, 20, Right), 40);
        assert_eq!(grid_step(5, 60, 20, Down), 25);
        assert_eq!(grid_step(45, 60, 20, Down), 5);
        assert_eq!(grid_step(5, 60, 20, Up), 45);
        assert_eq!(grid_step(25, 60, 20, Up), 5);
        // Thirty pearls: the second row is ten long.
        assert_eq!(grid_step(5, 30, 20, Down), 25);
        assert_eq!(grid_step(15, 30, 20, Down), 15);
        assert_eq!(grid_step(25, 30, 20, Down), 5);
        assert_eq!(grid_step(15, 30, 20, Up), 15);
        assert_eq!(grid_step(5, 30, 20, Up), 25);
        assert_eq!(grid_step(29, 30, 20, Right), 20);
        assert_eq!(grid_step(20, 30, 20, Left), 29);
        // One row: up and down stay.
        assert_eq!(grid_step(3, 10, 20, Down), 3);
        assert_eq!(grid_step(0, 0, 20, Down), 0);
    }

    /// Run 0326: the race prompt opened and was declined by the same CROSS,
    /// eight times in three seconds. Before its input-ready only BACK is
    /// taken (`fe_screen_sounds::reaches`); after it the focused row is.
    #[test]
    fn the_race_prompt_takes_only_back_before_its_input_ready() {
        let mut settings = Settings::default();
        let mut menu = Menu::new();
        menu.open_at(Page::RacePrompt);
        menu.select(Page::RacePrompt, 1);
        let every = Buttons {
            up: true,
            down: true,
            left: true,
            right: true,
            cross: true,
            square: true,
            back: false,
        };
        assert_eq!(every.before_focus(), Buttons::default());
        let cross = Buttons {
            cross: true,
            ..Buttons::default()
        };
        assert_eq!(
            menu.handle(cross.before_focus(), &mut settings, 2),
            Outcome::Nothing
        );
        assert_eq!(menu.page(), Page::RacePrompt);
        assert!(matches!(
            menu.handle(cross, &mut settings, 2),
            Outcome::Picked {
                page: Page::RacePrompt,
                ..
            }
        ));
        let back = Buttons {
            back: true,
            ..Buttons::default()
        };
        assert_eq!(back.before_focus(), back);
        menu.open_at(Page::RacePrompt);
        assert_eq!(
            menu.handle(back.before_focus(), &mut settings, 2),
            Outcome::Resume
        );
        // The Cheats page, opened by free roam's chord, resumes too.
        menu.open_at(Page::Cheats);
        assert!(Page::Cheats.is_list());
        assert_eq!(
            menu.handle(back.before_focus(), &mut settings, 25),
            Outcome::Resume
        );
    }

    /// A page the crib opens goes back to the crib, once; the crib is a
    /// list.
    #[test]
    fn the_cribs_pages_go_back_to_it() {
        let mut settings = Settings::default();
        let back = Buttons {
            back: true,
            ..Buttons::default()
        };
        assert!(Page::Crib.is_list());
        assert_eq!(Page::ALL.iter().filter(|&&p| p == Page::Crib).count(), 1);
        let mut menu = Menu::new();
        menu.open_at(Page::Garage);
        menu.set_back(Page::Garage, Page::Crib);
        // The crib's map asks to race only when opened from the crib.
        assert_eq!(menu.goes_back_to(Page::Garage), Some(Page::Crib));
        assert_eq!(menu.goes_back_to(Page::WorldMap), None);
        assert_eq!(
            menu.handle(back, &mut settings, 0),
            Outcome::Opened(Page::Crib)
        );
        assert_eq!(menu.goes_back_to(Page::Garage), None);
        menu.open_at(Page::Garage);
        assert_eq!(
            menu.handle(back, &mut settings, 0),
            Outcome::Opened(Page::Root)
        );
        // Deeper pages go to their parents, the hub then to the crib.
        menu.open_at(Page::Garage);
        menu.set_back(Page::Garage, Page::Crib);
        menu.open_page_keeping_back(Page::BodyShop);
        assert_eq!(
            menu.handle(back, &mut settings, 0),
            Outcome::Opened(Page::Garage)
        );
        assert_eq!(
            menu.handle(back, &mut settings, 0),
            Outcome::Opened(Page::Crib)
        );
    }

    /// View Rewards' pages: once each, lists, BACK to their parents and
    /// the options to the crib.
    #[test]
    fn a_unique_choice_asks_before_its_skip() {
        let mut settings = Settings::default();
        let back = Buttons {
            back: true,
            ..Buttons::default()
        };
        let mut menu = Menu::new();
        menu.open_at(Page::UniqueChoice);
        assert!(Page::UniqueChoice.is_list() && Page::UniqueSkip.is_list());
        assert_eq!(
            menu.handle(back, &mut settings, 0),
            Outcome::Opened(Page::UniqueSkip)
        );
        assert_eq!(
            menu.handle(back, &mut settings, 0),
            Outcome::Opened(Page::UniqueChoice)
        );
    }

    #[test]
    fn the_reward_pages_go_back_to_the_crib() {
        let mut settings = Settings::default();
        let back = Buttons {
            back: true,
            ..Buttons::default()
        };
        for page in [
            Page::RewardOptions,
            Page::RewardGallery,
            Page::RewardSponsors,
        ] {
            assert!(page.is_list());
            assert_eq!(Page::ALL.iter().filter(|&&p| p == page).count(), 1);
        }
        let mut menu = Menu::new();
        for (page, parent) in [
            (Page::RewardGallery, Page::RewardOptions),
            (Page::RewardSponsors, Page::RewardOptions),
            (Page::RewardOptions, Page::Crib),
        ] {
            menu.open_at(page);
            assert_eq!(menu.handle(back, &mut settings, 0), Outcome::Opened(parent));
        }
    }

    /// The crib's Change Parts is the career garage's customisation: Body,
    /// Performance and Specialties, kept under its shops and gone once BACK
    /// leaves it; the Garage opened anywhere else keeps its six rows.
    #[test]
    fn change_parts_is_the_career_garages_customisation() {
        let mut settings = Settings::default();
        let back = Buttons {
            back: true,
            ..Buttons::default()
        };
        let cross = Buttons {
            cross: true,
            ..Buttons::default()
        };
        let mut menu = Menu::new();
        menu.open_at(Page::Garage);
        menu.set_back(Page::Garage, Page::Crib);
        menu.set_car_shop();
        assert_eq!(menu.row_count(0), 3);
        assert_eq!(menu.selected_entry(), Some(Entry::Open(Page::BodyShop)));
        assert_eq!(
            menu.handle(cross, &mut settings, 0),
            Outcome::Opened(Page::BodyShop)
        );
        assert_eq!(
            menu.handle(back, &mut settings, 0),
            Outcome::Opened(Page::Garage)
        );
        assert!(menu.car_shop());
        assert_eq!(menu.entries(Page::Garage), CAR_SHOP);
        assert_eq!(
            menu.handle(back, &mut settings, 0),
            Outcome::Opened(Page::Crib)
        );
        assert!(!menu.car_shop());
        assert_eq!(menu.entries(Page::Garage).len(), 6);
        menu.set_car_shop();
        menu.open_at(Page::Garage);
        assert_eq!(menu.row_count(0), 6);
    }

    /// Performance Tuning goes back where it was opened from: the Garage,
    /// or the Performance shop's categories.
    #[test]
    fn tuning_goes_back_where_it_came_from() {
        let mut settings = Settings::default();
        let back = Buttons {
            back: true,
            ..Buttons::default()
        };
        let mut menu = Menu::new();
        menu.open_at(Page::TuneModes);
        assert_eq!(
            menu.handle(back, &mut settings, 5),
            Outcome::Opened(Page::Garage)
        );
        menu.set_tune_from(Page::Performance);
        menu.open_at(Page::TuneModes);
        assert_eq!(
            menu.handle(back, &mut settings, 5),
            Outcome::Opened(Page::Performance)
        );
        assert_eq!(Page::TuneMain.parent(), Page::TuneModes);
    }

    /// A window shorter than the list keeps the selection inside itself at
    /// both ends and never runs off the list.
    #[test]
    fn the_window_keeps_the_selection_visible() {
        for selected in 0..12 {
            let first = menu_window_start(selected, 12, 6);
            assert!(
                first <= selected,
                "selected {selected} fell above the window"
            );
            assert!(
                selected < first + 6,
                "selected {selected} fell below the window starting at {first}"
            );
            assert!(first + 6 <= 12, "the window ran past the list");
        }
    }

    /// A list that fits shows from the top, whatever is selected.
    #[test]
    fn a_list_that_fits_does_not_scroll() {
        for selected in 0..4 {
            assert_eq!(menu_window_start(selected, 4, 6), 0);
        }
    }

    /// And an empty list cannot underflow the subtraction.
    #[test]
    fn an_empty_list_is_handled() {
        assert_eq!(menu_window_start(0, 0, 6), 0);
        assert_eq!(menu_window_start(3, 2, 6), 0);
    }

    /// Every teleport names a record the streamer will load, and no two carry
    /// the same label, because the label is all the menu shows.
    #[test]
    fn every_teleport_is_reachable_and_named_once() {
        for target in TELEPORTS.iter() {
            assert!(
                PRIMARY_RECORDS.contains(&target.record),
                "{} names record {}, outside 26..=280",
                target.name,
                target.record
            );
            assert!(!target.name.is_empty());
            assert_eq!(
                TELEPORTS
                    .iter()
                    .filter(|other| other.name == target.name)
                    .count(),
                1,
                "{} appears twice",
                target.name
            );
        }
    }

    /// Every drive surface on the map lies in x -3261..2034, y -2171..3143 and
    /// z -20.1..385.7 (`climbingfaces`, 2026-09-24). A target outside that is
    /// a transcription slip rather than a location. The bounds this had until
    /// then were a guess at the town, and the hills are well outside it.
    #[test]
    fn every_teleport_sits_inside_the_map() {
        for target in TELEPORTS.iter() {
            assert!(
                (-3300.0..2100.0).contains(&target.x),
                "{} x {}",
                target.name,
                target.x
            );
            assert!(
                (-2200.0..3200.0).contains(&target.y),
                "{} y {}",
                target.name,
                target.y
            );
            assert!(
                (-25.0..390.0).contains(&target.ground),
                "{} ground {}",
                target.name,
                target.ground
            );
            assert!(
                target.spawn_height() > target.ground,
                "{} would spawn inside the road",
                target.name
            );
            assert!(
                target.heading.abs() <= std::f32::consts::PI,
                "{} heading {} is not a wrapped angle",
                target.name,
                target.heading
            );
        }
    }

    /// Every default lies inside its own range, and the log names are
    /// unique, since they are what a summary line is read by.
    #[test]
    fn every_default_is_in_range_and_every_log_name_unique() {
        let settings = Settings::new();
        for key in Key::ALL {
            let spec = key.spec();
            if let Kind::Slider { min, max, .. } = spec.kind {
                assert!(
                    (min..=max).contains(&spec.default),
                    "{} default {} outside {min}..{max}",
                    spec.label,
                    spec.default
                );
            }
            assert!(settings.is_default(key));
            assert_eq!(
                Key::ALL
                    .iter()
                    .filter(|other| other.spec().log == spec.log)
                    .count(),
                1,
                "{} logged twice",
                spec.log
            );
            assert_eq!(Key::ALL[key.index()], key, "ALL is out of order at {key:?}");
        }
        assert!(!settings.any_tuned());
        assert_eq!(settings.tuned_summary(), "none");
    }

    /// The performance shop's three screens are lists under the garage.
    #[test]
    fn the_performance_shop_is_three_lists() {
        for page in [Page::Performance, Page::PerfPackage, Page::PerfParts] {
            assert!(page.is_list() && page.entries().is_empty(), "{page:?}");
        }
        assert_eq!(Page::Performance.parent(), Page::Garage);
        assert_eq!(Page::PerfParts.parent().parent(), Page::Performance);
    }

    /// From either end of its range, stepping towards the default lands on
    /// it exactly: canon is always reachable, and X is not the only way back.
    #[test]
    fn every_slider_steps_onto_its_default_from_both_ends() {
        for key in Key::ALL {
            let Kind::Slider { min, max, .. } = key.spec().kind else {
                continue;
            };
            for (start, direction) in [(min, 1), (max, -1)] {
                let mut settings = Settings::new();
                settings.set(key, start);
                let mut presses = 0;
                while !settings.is_default(key) {
                    let before = settings.get(key);
                    settings.adjust(key, direction);
                    presses += 1;
                    assert!(
                        settings.get(key) != before || settings.is_default(key),
                        "{key:?} stuck at {before}"
                    );
                    assert!(presses < 200, "{key:?} never reached its default");
                }
                assert_eq!(settings.get(key), settings.default_of(key), "{key:?}");
            }
        }
    }

    /// Line 8: Traffic at Original is the original's count, today's
    /// behaviour; each step on is 0 to 24 cars, 0 none.
    #[test]
    fn the_traffic_row_is_the_originals_count_or_a_number() {
        let mut settings = Settings::new();
        assert_eq!(settings.traffic_count(), None);
        assert!(settings.traffic_on());
        assert_eq!(settings.format(Key::Traffic), "Original");
        settings.adjust(Key::Traffic, 1);
        assert_eq!(settings.traffic_count(), Some(0));
        assert!(!settings.traffic_on());
        assert_eq!(settings.format(Key::Traffic), "0");
        for _ in 0..40 {
            settings.adjust(Key::Traffic, 1);
        }
        assert_eq!(settings.traffic_count(), Some(24));
        assert_eq!(settings.format(Key::Traffic), "24");
        assert_eq!(Key::Traffic.spec().source, Source::Ours);
    }

    /// The rows' colours: the original's option rows white, a row it lacks
    /// blue; on the Developer pages a value blue at its default and orange
    /// off it, where other pages mark a changed one " *".
    #[test]
    fn a_rows_colours_say_whose_it_is_and_whether_it_changed() {
        let mut settings = Settings::new();
        assert!(!Page::Display.under_developer());
        assert!(Page::SoundLevels.under_developer());
        assert!(Page::WorldLight.under_developer());
        assert!(!Page::Root.under_developer());
        assert_eq!(
            row_look(Page::Display, Key::LampGlow, &settings),
            (false, ValueShade::Marked)
        );
        assert!(row_look(Page::Display, Key::AntiAliasing, &settings).0);
        // A Developer page's row at the original's value is still not one
        // of the original's options.
        assert_eq!(
            row_look(Page::WorldLight, Key::Emissive, &settings),
            (true, ValueShade::Default)
        );
        settings.set(Key::Emissive, 1.5);
        assert_eq!(
            row_look(Page::WorldLight, Key::Emissive, &settings),
            (true, ValueShade::Changed)
        );
        assert_eq!(
            row_look(Page::SoundLevels, Key::SoundGear, &settings),
            (true, ValueShade::Default)
        );
        settings.set(Key::LampGlow, 0.5);
        assert_eq!(
            row_look(Page::Display, Key::LampGlow, &settings),
            (false, ValueShade::Marked)
        );
    }

    /// A tuned setting shows in the summary with its default beside it.
    #[test]
    fn the_tuned_summary_names_value_and_default() {
        let mut settings = Settings::new();
        settings.set(Key::LampGlow, 2.0);
        settings.set(Key::MapMode, 0.0);
        assert!(settings.any_tuned());
        assert_eq!(
            settings.tuned_summary(),
            "glow=2.00(1.00) map_mode=Off(Rotate)"
        );
        settings.reset(Key::LampGlow);
        settings.reset(Key::MapMode);
        assert!(!settings.any_tuned());
    }

    /// A default the car supplies becomes what reset returns to.
    #[test]
    fn an_adopted_default_is_the_reset_target() {
        let mut settings = Settings::new();
        settings.adopt_default(Key::Emissive, 1.70);
        assert!(settings.is_default(Key::Emissive));
        settings.adjust(Key::Emissive, 1);
        assert!((settings.get(Key::Emissive) - 1.75).abs() < 1e-4);
        settings.reset(Key::Emissive);
        assert_eq!(settings.get(Key::Emissive), 1.70);
    }

    /// Every setting sits on exactly one page, every page is reachable from
    /// the root, and each page's parent lists it.
    #[test]
    #[cfg(not(feature = "public"))] // the development build's pages or bindings
    fn every_setting_has_one_page_and_every_page_a_way_in() {
        // The Language row is the front end's alone (`GAMEPLAY_FRONT_END`).
        for key in Key::ALL.into_iter().filter(|&key| key != Key::Language) {
            let pages = Page::ALL
                .iter()
                .filter(|page| page.entries().contains(&Entry::Setting(key)))
                .count();
            // The main menu's own rows (`0x4B6E60`'s Audio Mode, `0x4B7CD0`'s
            // Ask for Transmission) are on no pause page.
            let want = usize::from(!FRONT_END_ONLY.contains(&key));
            assert_eq!(pages, want, "{key:?} is on {pages} pages");
        }
        for page in Page::ALL {
            // A list's row opens its child: the Body shop's slots open their
            // parts. The crib opens at its door, not from the root, the
            // Cheats page at free roam's chord, and LAN Options from the
            // main menu's Options in a LAN session.
            if page == Page::Root
                || page == Page::Crib
                || page == Page::Cheats
                || page == Page::LanOptions
                || page.parent().is_list()
            {
                continue;
            }
            assert!(
                page.parent().entries().contains(&Entry::Open(page)),
                "{page:?}'s parent {:?} does not list it",
                page.parent()
            );
            let mut at = page;
            for _ in 0..3 {
                at = at.parent();
            }
            assert_eq!(at, Page::Root, "{page:?} is more than three deep");
        }
    }

    fn press(menu: &mut Menu, settings: &mut Settings, buttons: Buttons) -> Outcome {
        menu.handle(buttons, settings, 6)
    }

    fn buttons(set: impl Fn(&mut Buttons)) -> Buttons {
        let mut buttons = Buttons::default();
        set(&mut buttons);
        buttons
    }

    /// Feedback greyed with no controller that vibrates (`0x87078C`): the
    /// cursor passes over it both ways, X and SQUARE leave it be; with one,
    /// it is a row like the rest.
    #[test]
    fn feedback_is_greyed_without_a_controller_that_vibrates() {
        let up = buttons(|b| b.up = true);
        let down = buttons(|b| b.down = true);
        let cross = buttons(|b| b.cross = true);
        let square = buttons(|b| b.square = true);
        let feedback = Page::Player
            .entries()
            .iter()
            .position(|&e| e == Entry::Setting(Key::Feedback))
            .unwrap();
        let mut menu = Menu::new();
        let mut settings = Settings::new();
        menu.open_at(Page::Player);
        assert!(menu.greyed(Entry::Setting(Key::Feedback)));
        assert!(!menu.greyed(Entry::Setting(Key::Gauges)));
        menu.select(Page::Player, feedback - 1);
        press(&mut menu, &mut settings, down);
        assert_eq!(menu.selected(), feedback + 1, "passed over going down");
        press(&mut menu, &mut settings, up);
        assert_eq!(menu.selected(), feedback - 1, "passed over going up");
        // SQUARE's page reset leaves Feedback as it is.
        settings.set(Key::Feedback, 0.0);
        press(&mut menu, &mut settings, square);
        assert_eq!(settings.get(Key::Feedback), 0.0);
        // A controller that vibrates: selectable and flipped.
        menu.set_vibration(true);
        assert!(!menu.greyed(Entry::Setting(Key::Feedback)));
        menu.select(Page::Player, feedback);
        assert!(matches!(
            press(&mut menu, &mut settings, cross),
            Outcome::Changed {
                key: Key::Feedback,
                ..
            }
        ));
        assert_eq!(settings.get(Key::Feedback), 1.0);
        // Selected by hand: X there moves the cursor on and changes nothing.
        menu.set_vibration(false);
        menu.select(Page::Player, feedback);
        assert_eq!(press(&mut menu, &mut settings, cross), Outcome::Nothing);
        assert_eq!(settings.get(Key::Feedback), 1.0);
        assert_eq!(menu.selected(), feedback + 1);
        // Let go while on Feedback: the cursor moves on before any press.
        menu.set_vibration(true);
        menu.select(Page::Player, feedback);
        menu.set_vibration(false);
        assert_eq!(menu.selected(), feedback + 1);
        assert_eq!(press(&mut menu, &mut settings, up), Outcome::Moved);
        assert_eq!(menu.selected(), feedback - 1);
        assert_eq!(settings.get(Key::Feedback), 1.0);
    }

    /// The original's widget menus (`0x5390E0`) and the rims', spinners'
    /// and neon overlay's lists (`0x5437C0`) stop at their ends, a press
    /// past one moving nothing; the port's other lists wrap.
    /// `0x5390E0` passes inactive widgets but stops on the list's tail or
    /// head, live or not: a step with no live row left that way lands on
    /// the greyed end row, and from it UP finds the live row before.
    #[test]
    fn a_held_step_lands_on_a_greyed_end_row() {
        let open = |at: usize| at != 3 && at != 0;
        assert_eq!(held_step(1, 4, false, &open), Some(2));
        assert_eq!(held_step(2, 4, false, &open), Some(3), "the greyed tail");
        assert_eq!(held_step(3, 4, false, &open), None);
        assert_eq!(held_step(3, 4, true, &open), Some(2));
        assert_eq!(held_step(1, 4, true, &open), Some(0), "the greyed head");
        assert_eq!(held_step(0, 0, true, &open), None);
        // Through the menu: Player with Feedback greyed, held at its ends.
        let mut settings = Settings::new();
        let mut menu = Menu::new();
        menu.open_page_keeping_back(Page::Player);
        let feedback = Page::Player
            .entries()
            .iter()
            .position(|&e| e == Entry::Setting(Key::Feedback))
            .unwrap();
        menu.selected[Page::Player.index()] = feedback - 1;
        let down = buttons(|b| b.down = true);
        assert_eq!(menu.handle(down, &mut settings, 0), Outcome::Moved);
        assert_eq!(menu.selected(), feedback + 1, "a greyed row between passed");
    }

    #[test]
    fn the_originals_stopping_lists_hold_at_their_ends() {
        let up = buttons(|b| b.up = true);
        let down = buttons(|b| b.down = true);
        let mut settings = Settings::new();
        let mut menu = Menu::new();
        // A widget menu: the options' Audio page.
        menu.open_at(Page::Audio);
        let rows = Page::Audio.entries().len();
        assert!(menu.holds_at_ends(Page::Audio));
        assert_eq!(press(&mut menu, &mut settings, up), Outcome::Nothing);
        assert_eq!(menu.selected(), 0, "held at the first");
        for at in 1..rows {
            assert_eq!(press(&mut menu, &mut settings, down), Outcome::Moved);
            assert_eq!(menu.selected(), at);
        }
        assert_eq!(press(&mut menu, &mut settings, down), Outcome::Nothing);
        assert_eq!(menu.selected(), rows - 1, "held at the last");
        assert_eq!(press(&mut menu, &mut settings, up), Outcome::Moved);
        // The rims' and spinners' lists, six rows (`press`'s list).
        for page in [Page::Rims, Page::Spinners] {
            menu.open_at(page);
            assert_eq!(press(&mut menu, &mut settings, up), Outcome::Nothing);
            assert_eq!(menu.selected(), 0, "{page:?} held at the first");
            for _ in 1..6 {
                assert_eq!(press(&mut menu, &mut settings, down), Outcome::Moved);
            }
            assert_eq!(press(&mut menu, &mut settings, down), Outcome::Nothing);
            assert_eq!(menu.selected(), 5, "{page:?} held at the last");
        }
        // The neon overlay's list as its caller says, and every other row
        // of the Car Specialties shop (`0x560920`, `0x55D660`) with it.
        menu.open_at(Page::SpecialtyParts);
        for neon in [true, false] {
            menu.set_list_holds(neon);
            menu.select(Page::SpecialtyParts, 0);
            assert_eq!(press(&mut menu, &mut settings, up), Outcome::Nothing);
            assert_eq!(menu.selected(), 0, "the specialty list held, neon {neon}");
        }
        menu.set_list_holds(false);
        // The parts browser (`0x566490`): the slots' row (`0x54F9F0`) and a
        // slot's parts (`0x55EBA0`), the Body shop's and the vinyls'; the
        // decals' list (`0x560100`). A press past an end moves nothing, so
        // `menu_sound` plays nothing, as the original's only short of one.
        for page in [
            Page::BodyShop,
            Page::BodyParts,
            Page::VinylCategories,
            Page::Vinyls,
            Page::Decals,
        ] {
            menu.open_at(page);
            assert!(menu.holds_at_ends(page), "{page:?}");
            assert_eq!(press(&mut menu, &mut settings, up), Outcome::Nothing);
            assert_eq!(menu.selected(), 0, "{page:?} held at the first");
            for _ in 1..6 {
                assert_eq!(press(&mut menu, &mut settings, down), Outcome::Moved);
            }
            assert_eq!(press(&mut menu, &mut settings, down), Outcome::Nothing);
            assert_eq!(menu.selected(), 5, "{page:?} held at the last");
            assert_eq!(press(&mut menu, &mut settings, up), Outcome::Moved);
            assert_eq!(menu.selected(), 4);
        }
        // The icon scrollers (`0x543D40`, their wrap flag 0) and the
        // performance parts' and tuning sliders' widget menus (`0x5390E0`)
        // drawn as lists: held too.
        for page in [
            Page::RaceMenu,
            Page::CarSelect,
            Page::Crib,
            Page::RewardOptions,
            Page::RewardGallery,
            Page::RewardSponsors,
            Page::Performance,
            Page::PerfPackage,
            Page::PerfParts,
            Page::RimBrands,
            Page::GraphicsShop,
            Page::PaintAreas,
            Page::VinylLayers,
            Page::DecalZones,
            Page::Specialties,
            Page::Neon,
            Page::TrunkAudio,
            Page::TrunkSlots,
            Page::UniqueChoice,
            Page::TuneModes,
            Page::TuneMain,
            Page::TuneCategories,
            Page::TuneSliders,
        ] {
            menu.open_at(page);
            assert!(menu.holds_at_ends(page), "{page:?}");
            assert_eq!(press(&mut menu, &mut settings, up), Outcome::Nothing);
            assert_eq!(menu.selected(), 0, "{page:?} held at the first");
            for _ in 1..6 {
                assert_eq!(press(&mut menu, &mut settings, down), Outcome::Moved);
            }
            assert_eq!(press(&mut menu, &mut settings, down), Outcome::Nothing);
            assert_eq!(menu.selected(), 5, "{page:?} held at the last");
        }
        for page in [Page::Root, Page::Options, Page::Garage] {
            assert!(menu.holds_at_ends(page), "{page:?}");
        }
        // The port's own lists, the World Map's legend (`0x4B1060` wraps)
        // and the dyno's run (no PAD_UP) still wrap.
        for page in [
            Page::Races,
            Page::Movies,
            Page::TestList,
            Page::Teleport,
            Page::WorldMap,
            Page::Dyno,
            Page::Bindings,
        ] {
            assert!(!menu.holds_at_ends(page), "{page:?}");
        }
    }

    /// Down into Developer > World light, a slider moved, back out again.
    #[test]
    #[cfg(not(feature = "public"))] // the development build's pages or bindings
    fn the_menu_opens_adjusts_and_goes_back() {
        let up = buttons(|b| b.up = true);
        let down = buttons(|b| b.down = true);
        let right = buttons(|b| b.right = true);
        let cross = buttons(|b| b.cross = true);
        let back = buttons(|b| b.back = true);
        let mut menu = Menu::new();
        let mut settings = Settings::new();
        // The root holds at its ends, as `UI_Pause`'s scroller does.
        assert_eq!(press(&mut menu, &mut settings, up), Outcome::Nothing);
        assert_eq!(menu.selected(), 0, "up held at the first");
        assert_eq!(press(&mut menu, &mut settings, down), Outcome::Moved);
        assert_eq!(press(&mut menu, &mut settings, up), Outcome::Moved);
        assert_eq!(menu.selected(), 0);
        assert_eq!(
            press(&mut menu, &mut settings, cross),
            Outcome::Resume,
            "the first row returns to the drive"
        );
        for _ in 0..3 {
            press(&mut menu, &mut settings, down);
        }
        assert_eq!(
            press(&mut menu, &mut settings, cross),
            Outcome::Opened(Page::Options)
        );
        for _ in 0..5 {
            press(&mut menu, &mut settings, down);
        }
        assert_eq!(
            press(&mut menu, &mut settings, cross),
            Outcome::Opened(Page::Developer)
        );
        for _ in 0..5 {
            press(&mut menu, &mut settings, down);
        }
        assert_eq!(
            press(&mut menu, &mut settings, cross),
            Outcome::Opened(Page::WorldLight)
        );
        // The original's labels read by hash, nothing without a file.
        assert_eq!(
            menu.page().title(&crate::language::Strings::default()),
            "DEVELOPER - WORLD LIGHT"
        );
        assert_eq!(
            press(&mut menu, &mut settings, right),
            Outcome::Changed {
                key: Key::Emissive,
                old: 1.0,
                new: 1.05
            }
        );
        assert!(!settings.is_default(Key::Emissive));
        assert_eq!(
            press(&mut menu, &mut settings, cross),
            Outcome::Changed {
                key: Key::Emissive,
                old: 1.05,
                new: 1.0
            }
        );
        assert_eq!(
            press(&mut menu, &mut settings, back),
            Outcome::Opened(Page::Developer)
        );
        assert_eq!(
            press(&mut menu, &mut settings, back),
            Outcome::Opened(Page::Options)
        );
        assert_eq!(
            press(&mut menu, &mut settings, back),
            Outcome::Opened(Page::Root)
        );
        assert_eq!(menu.selected(), 3, "the root kept its selection");
        // The root resumes on CIRCLE as on START (`0x4C2170`).
        assert_eq!(press(&mut menu, &mut settings, back), Outcome::Resume);
    }

    /// SQUARE puts back its own page's settings and no other's.
    #[test]
    fn square_resets_only_the_page_showing() {
        let square = buttons(|b| b.square = true);
        let mut menu = Menu::new();
        let mut settings = Settings::new();
        settings.set(Key::LampGlow, 2.0);
        settings.set(Key::Emissive, 0.5);
        menu.page = Page::Display;
        assert_eq!(
            press(&mut menu, &mut settings, square),
            Outcome::PageReset(Page::Display)
        );
        assert!(settings.is_default(Key::LampGlow));
        assert!(!settings.is_default(Key::Emissive));
        assert_eq!(press(&mut menu, &mut settings, square), Outcome::Nothing);
    }

    /// X flips a toggle, and a list page hands back the row picked.
    #[test]
    fn a_toggle_flips_and_a_list_picks() {
        let down = buttons(|b| b.down = true);
        let cross = buttons(|b| b.cross = true);
        let mut menu = Menu::new();
        let mut settings = Settings::new();
        menu.page = Page::Handling;
        assert_eq!(
            press(&mut menu, &mut settings, cross),
            Outcome::Changed {
                key: Key::PhysicsPerFrame,
                old: 1.0,
                new: 0.0
            }
        );
        assert!(!settings.on(Key::PhysicsPerFrame));
        menu.page = Page::Teleport;
        press(&mut menu, &mut settings, down);
        press(&mut menu, &mut settings, down);
        assert_eq!(
            press(&mut menu, &mut settings, cross),
            Outcome::Picked {
                page: Page::Teleport,
                index: 2
            }
        );
        assert_eq!(
            menu.handle(down, &mut settings, 0),
            Outcome::Nothing,
            "an empty list"
        );
    }

    /// Weight Transfer is Gameplay's blue row, Off in Street X by default:
    /// on everywhere else, off in Street X; On and Off everywhere.
    #[test]
    fn weight_transfer_is_off_in_street_x_by_default() {
        let mut settings = Settings::new();
        assert_eq!(Key::WeightTransfer.spec().source, Source::Ours);
        let gameplay = Entry::Setting(Key::WeightTransfer);
        assert!(Page::Gameplay.entries().contains(&gameplay));
        assert!(GAMEPLAY_FRONT_END.contains(&gameplay));
        assert!(!Page::Handling.entries().contains(&gameplay));
        assert!(settings.weight_transfer(false) && !settings.weight_transfer(true));
        settings.set(Key::WeightTransfer, 0.0);
        assert!(settings.weight_transfer(false) && settings.weight_transfer(true));
        settings.set(Key::WeightTransfer, 2.0);
        assert!(!settings.weight_transfer(false) && !settings.weight_transfer(true));
    }
}
