//! The photo shoots' screens and the photo camera (item 70, research note N40 and
//! N46's screens; `tools/research-next/n40_*`, `n46_*`): what the career's
//! mandatory shoots and covers (`career_shoots`) show in place of a notice.
//!
//! - **The engage dialog** (`UI_EngageEventDialog.fng`, `0x4991B0`): at a
//!   photographer's zone the resource's own text, its typed body and subject
//!   (`0x514860`, `0x514910`), the sender line `From: %s` with a name drawn
//!   from the 53 of `0x7F6CD0` (`0x4FE970`), and one button, Button3
//!   relabelled Continue (`0xDE02CF84`); Accept and Decline are hidden and
//!   Back does nothing while a resource is active (`0x498F00`). Continue runs
//!   `0x498E70`.
//! - **A DVD (type 2): the camera screen** (`UI_ShowCase_Preview.fng`,
//!   `0x4CE770`): the reward on entry (`0x541930`), the authored setup by the
//!   cover key (`0x510840`, setup 0 when none, `0x4B57B0`) and its random
//!   picks (`0x510680`), the view from the setup's camera preset on mover 20
//!   (`0x4B5730`, `0x4463C0`, `0x446400`, `0x44EF60`). Four tabs (`0x4CEA70`):
//!   Control Car (`0x4B5C70`), Show Off (`0x4B5D80`, the openings
//!   `0x4B5AD0`), Cycle Cameras (`0x4B5EA0`, `0x510710`) and Take Picture
//!   (`0x4CF460`): the frame fades in over the world and the setup's art
//!   (`MagazineMast`, `MagazineExtra`) over the viewfinder; Accept completes
//!   the row (`0x533680`) and then asks "Do you want to save this DVD?"
//!   (`GenericDialog_SMALL.fng`, `0xE9641A65`) as the generic question
//!   (`0x558790`, `0x54C050`): it opens on No, LEFT and RIGHT sound on every
//!   press, CROSS plays SELECT, CIRCLE plays BACK and stays (its message is
//!   0); either answer leaves (`0x499FA0`).
//! - **A cover (type 4)** (`UI_MagazineReward.fng`, `0x565750`, `0x523D00`):
//!   the cover record by the key (`0x510790`, cover 0 when none), its random
//!   art, view and environment (`0x5105C0`), `MagazineBack` behind the car
//!   and `MagazineMast`, `MagazineChick` and `MagazineExtra` over it, then
//!   Continue to the world.
//!
//! The tables are `FRONTEND/MAGAZINES_SHOWCASE.BIN` (`0x30231`: 42 camera
//! presets, one effect, 14 setups) and `FRONTEND/MAGAZINES_FRONTEND.BIN`
//! (`0x30230`: 37 garage views, 3 environments, 16 covers); the art is
//! packed in `MAGAZINES_STREAMING_LOW.BIN` for the camera (`0x510940(1)`)
//! and `_HIGH.BIN` for a cover (`0x510940(0)`).

use crate::fe_sounds::Action as Sound;
use crate::feng::{Change, Changes, Package};

// ---------------------------------------------------------------------------
// Packages and objects
// ---------------------------------------------------------------------------

pub const ENGAGE_PACKAGE: &str = "UI_EngageEventDialog.fng";
pub const PREVIEW_PACKAGE: &str = "UI_ShowCase_Preview.fng";
pub const REWARD_PACKAGE: &str = "UI_MagazineReward.fng";
pub const BACK_PACKAGE: &str = "UI_MagazineBack.fng";
pub const QUESTION_PACKAGE: &str = "GenericDialog_SMALL.fng";

/// The packed art: the camera's (`0x510940(1, 1)`) and a cover's
/// (`0x510940(0, 0)`), `0x7FA294`'s two names.
pub const ART_LOW: &str = "FRONTEND/MAGAZINES_STREAMING_LOW.bin";
pub const ART_HIGH: &str = "FRONTEND/MAGAZINES_STREAMING_HIGH.bin";
pub const SHOWCASE_FILE: &str = "FRONTEND/MAGAZINES_SHOWCASE.BIN";
pub const FRONTEND_FILE: &str = "FRONTEND/MAGAZINES_FRONTEND.BIN";

/// The engage dialog's objects (`objective_dialogue`'s, N14; copied so the
/// Vita's build needs no task module, and tested equal).
pub mod engage {
    pub const ACCEPT: u32 = 0xD72F_002A;
    pub const CANCEL: u32 = 0x6385_7DE0;
    pub const THIRD: u32 = 0xB8A7_C6CE;
    pub const BODY: u32 = 0xDE07_5B62;
    pub const SUBJECT: u32 = 0x2C16_7533;
    pub const SENDER: u32 = 0xFECE_D617;
    pub const THIRD_LABEL: u32 = 0xDE02_CF84;
    pub const SENDER_LINE: u32 = 0x9F29_D70D;
    /// The resource types' (body, subject) keys (`0x5148F4`, `0x5149A4`):
    /// 1 a magazine's photo, 2 a DVD's, 3 and 4 their covers to view.
    pub const RESOURCE_KEYS: [(u32, u32); 4] = [
        (0x8FF3_F225, 0x1E4C_BC67),
        (0x1DEF_B577, 0x9982_9679),
        (0x74B2_A894, 0x1654_9076),
        (0xA747_EA86, 0xE0F2_E528),
    ];
    /// The two buttons' frames, hidden with a resource.
    pub const ACCEPT_FRAME: u32 = 0x949F_4947;
    pub const CANCEL_FRAME: u32 = 0x949F_4948;
    /// Button3's frame, shown and faded in with a resource.
    pub const THIRD_FRAME: u32 = 0xB100_0CC8;
}

/// The camera screen's objects (`0x4CE770`'s fields).
pub mod preview {
    /// The tabs' texts, Control Car to Take Picture (`+0x58`).
    pub const TEXTS: [u32; 4] = [0x95AD_0949, 0x95AD_094A, 0x95AD_094B, 0x95AD_094C];
    /// The tabs' boxes, by package index: the hash `0xC2EA8DEA` of the last
    /// is also the panel's (`+0x68`, `0x5379C0` finds the first).
    pub const BOXES: [usize; 4] = [48, 44, 40, 36];
    /// The mouse's brackets round each tab, which `Init` chains to `HIDE`.
    pub const BRACKETS: [u32; 4] = [0xF9F1_F5CD, 0xF9F1_F5CE, 0xF9F1_F5CF, 0xF9F1_F5D0];
    /// The PC buttons' labels and boards (`+0xBC`..`+0xD0`) and the mouse's
    /// glows under them.
    pub const LABELS: [u32; 3] = [0xB8A7_C6CC, 0xB8A7_C6CD, 0xB8A7_C6CE];
    pub const BOARDS: [u32; 3] = [0x69BA_0835, 0x69BA_0836, 0x69BA_0837];
    pub const GLOWS: [u32; 3] = [0xE0AF_7B8D, 0xE0AF_7B8E, 0xE0AF_7B8F];
    /// The frame round the viewfinder (`FadeIn` on Take Picture).
    pub const FRAME: u32 = 0x2253_BD97;
    /// The art over the viewfinder.
    pub const MAST: u32 = 0xB663_8240;
    pub const EXTRA: u32 = 0x824F_A72F;
}

/// The cover's objects (`0x565750`).
pub mod reward {
    pub const MAST: u32 = 0xB663_8240;
    pub const CHICK: u32 = 0x8222_7F6D;
    pub const EXTRA: u32 = 0x824F_A72F;
    /// `UI_MagazineBack.fng`'s, behind the car.
    pub const BACK: u32 = 0xB65D_77FC;
    /// The PC button's label (`0x495460(.., 0xDE02CF84)`), its board and its
    /// glow.
    pub const LABEL: u32 = 0xB8A7_C6CF;
    pub const BOARD: u32 = 0x69BA_0838;
    pub const GLOW: u32 = 0xE0AF_7B90;
    /// The console's prompts (flag `0x40`, and a group `Init` hides).
    pub const PROMPTS: [u32; 3] = [0x5B9D_88B9, 0x35E8_F0B2, 0x3231_94FD];
}

/// `GenericDialog_SMALL.fng`'s objects for two buttons.
pub mod question {
    pub const BODY: u32 = 0x1E26_40FA;
    pub const YES: u32 = 0xDA47_3D2F;
    pub const NO: u32 = 0xDA47_3D30;
    pub const YES_BOX: u32 = 0xB8A7_C6CC;
    pub const NO_BOX: u32 = 0xB8A7_C6CD;
    /// The single button's, hidden with two.
    pub const ONE: u32 = 0xDA47_3D31;
    pub const ONE_BOX: u32 = 0xB8A7_C6CE;
}

/// The language's keys.
pub mod text {
    pub const CONTINUE: u32 = 0xDE02_CF84;
    pub const SELECT: u32 = 0x79AD_657F;
    pub const BACK: u32 = 0x0013_35F0;
    pub const ACCEPT: u32 = 0x4F87_6B6F;
    pub const YES: u32 = 0x8857_9775;
    pub const NO: u32 = 0xBE50_3981;
    /// "Do you want to save this DVD?" for a DVD scene (`0x838578` 2) and
    /// "...this magazine?" otherwise (`0x4CEE9B`).
    pub const SAVE_DVD: u32 = 0xE964_1A65;
    pub const SAVE_MAGAZINE: u32 = 0x0331_2F33;
}

/// Script ids.
pub mod script {
    pub const HIGHLIGHT: u32 = 0x249D_B7B7;
    pub const UNHIGHLIGHT: u32 = 0x7AB5_521A;
    pub const FADE_IN: u32 = 0x5B0D_9106;
    /// A PC button's board's pulse.
    pub const INIT_PULSE: u32 = 0xA3E4_657B;
    /// A text's pulse and a button's, one loop.
    pub const PULSE_MS: f32 = 1200.0;
    pub const FADE_MS: f32 = 300.0;
    /// The engage dialog's fade (`FADEIN`, 180 ms, chained to `HIGHLIGHT`).
    pub const DIALOG_FADE_MS: f32 = 180.0;
}

// ---------------------------------------------------------------------------
// The sender
// ---------------------------------------------------------------------------

/// `0x7F6CD0`: the 53 names `0x4FE970` draws from (`SPEED2.EXE`'s `.data`,
/// pointers into `.rdata`; the executable is canon and the runtime never
/// reads it, so they are copied here).
pub const NAMES: [&str; 53] = [
    "Phil", "Scott", "Kristian", "Carl", "Steve", "Stefan", "Jason", "Greg", "Marc", "Audrey",
    "Ben", "Mike", "Vlad", "Russ", "Neil", "Mario", "Al", "Carla", "Frank", "Carol", "Serena",
    "Bill", "Antonio", "Michelle", "Vince", "Amy", "Matt", "Bryce", "Clarence", "Ryan", "Eric",
    "Daryl", "Stan", "Brent", "Dana", "Hector", "Stacey", "Alex", "Simon", "Timmy", "Terry",
    "Jackie", "Alden", "Jared", "Paul", "Arnel", "Jamey", "Brian", "Gary", "Lola", "Kirby", "Don",
    "Marcel",
];

/// `0x4FE970(out, 1)`: one name, the first draw of `0x43C1C0(0x35)` always
/// unused.
pub fn sender(draw: &mut dyn FnMut(u32) -> u32) -> &'static str {
    NAMES[draw(NAMES.len() as u32) as usize % NAMES.len()]
}

// ---------------------------------------------------------------------------
// The tables
// ---------------------------------------------------------------------------

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

/// A chunk's body at a file's top level.
fn chunk(bytes: &[u8], id: u32) -> Option<&[u8]> {
    let mut at = 0usize;
    while at + 8 <= bytes.len() {
        let (kind, size) = (u32_at(bytes, at)?, u32_at(bytes, at + 4)? as usize);
        let body = bytes.get(at + 8..at + 8 + size)?;
        if kind == id {
            return Some(body);
        }
        at += 8 + size;
    }
    None
}

fn words<const N: usize>(bytes: &[u8], at: usize) -> Option<[u32; N]> {
    let mut out = [0u32; N];
    for (k, word) in out.iter_mut().enumerate() {
        *word = u32_at(bytes, at + 4 * k)?;
    }
    Some(out)
}

/// A camera preset (`0x30231` `+0xC`, `0x2C` bytes): its hash, then the nine
/// fields `0x4463C0` copies into mover 20: azimuth and elevation (degrees),
/// distance, the target's offset in the car's ground frame, the field of
/// view (degrees) and two channels for the camera's `+0xB4` and `+0xB8`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Preset {
    pub hash: u32,
    pub fields: [f32; 9],
}

/// A DVD setup (`0x30231` `+0xC8C`, `0x38` bytes) as words: the key, the art
/// count `+8`, the extra art's `+0xC`, the cameras' `+0x10`, the effects'
/// `+0x14`, the art at `+0x18`, the extra at `+0x20`, the cameras at
/// `+0x24` and the effects at `+0x30`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Setup {
    pub words: [u32; 14],
}

impl Setup {
    pub fn key(&self) -> u32 {
        self.words[0]
    }
    fn count(&self, at: usize) -> u32 {
        self.words[at / 4]
    }
    fn word(&self, at: usize) -> u32 {
        self.words.get(at / 4).copied().unwrap_or(0)
    }
}

/// A cover (`0x30230` `+0x110C`, `0x68` bytes) as words: the key, six counts
/// at `+8`..`+0x1C` (back, mast, chick, extra, view, environment), and their
/// rows at `+0x20`, `+0x2C`, `+0x34`, `+0x48`, `+0x54` and `+0x60`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cover {
    pub words: [u32; 26],
}

impl Cover {
    pub fn key(&self) -> u32 {
        self.words[0]
    }
    fn count(&self, at: usize) -> u32 {
        self.words[at / 4]
    }
    fn word(&self, at: usize) -> u32 {
        self.words.get(at / 4).copied().unwrap_or(0)
    }
}

/// A cover's view (`0x30230` `+0xC`, `0x38` bytes; N46's "light" records):
/// its hash, the openings' bits (`0x523D00`: 1 the hood, 2 and 4 the doors,
/// 8 the trunk, `0x4C1860` at rate 20) and the twelve floats `0x4C2070`
/// takes, rows 2 to 13 (research note N56b, `n56_studio_spec.json`, read): the
/// car's turntable in degrees (`garage+0x274`, `0x4A6670`), the front
/// wheels' steering in degrees (`garage+0x25C`, `0x7F45A4`, `0x4A6E8B`),
/// the field of view in degrees (`0x44CE00`), the look-at, the eye, the
/// depth of field's pair (`view+0xB4`, `+0xB8`, zero in all 37, which turns
/// it off) and the roll about the eye-to-look axis in degrees (`0x444F66`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CoverView {
    pub hash: u32,
    pub flags: u32,
    pub floats: [f32; 12],
}

impl CoverView {
    pub fn turntable(&self) -> f32 {
        self.floats[0]
    }
    pub fn fov(&self) -> f32 {
        self.floats[2]
    }
    pub fn look(&self) -> [f32; 3] {
        [self.floats[3], self.floats[4], self.floats[5]]
    }
    pub fn eye(&self) -> [f32; 3] {
        [self.floats[6], self.floats[7], self.floats[8]]
    }
    pub fn hood(&self) -> bool {
        self.flags & 1 != 0
    }
    /// Row 3: the front wheels' steering, degrees.
    pub fn steering(&self) -> f32 {
        self.floats[1]
    }
    /// Row 13: the roll, degrees; only a positive one turns the view
    /// (`0x444DE0`).
    pub fn roll(&self) -> f32 {
        self.floats[11]
    }
}

/// The camera's tables, `MAGAZINES_SHOWCASE.BIN`'s `0x30231`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Showcase {
    pub presets: Vec<Preset>,
    pub effects: Vec<[u32; 3]>,
    pub setups: Vec<Setup>,
}

const SHOWCASE_CHUNK: u32 = 0x0003_0231;
const FRONTEND_CHUNK: u32 = 0x0003_0230;

impl Showcase {
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let body = chunk(bytes, SHOWCASE_CHUNK)?;
        let [presets, effects, setups] = words::<3>(body, 0)?;
        let mut out = Self::default();
        for i in 0..presets as usize {
            let at = 0xC + 0x2C * i;
            let [hash, _] = words::<2>(body, at)?;
            let fields = words::<9>(body, at + 8)?.map(f32::from_bits);
            out.presets.push(Preset { hash, fields });
        }
        for i in 0..effects as usize {
            out.effects.push(words::<3>(body, 0xB0C + 0xC * i)?);
        }
        for i in 0..setups as usize {
            out.setups.push(Setup {
                words: words::<14>(body, 0xC8C + 0x38 * i)?,
            });
        }
        Some(out)
    }

    /// `0x510840`: the setup of a cover key. The count it walks is the
    /// header's third, the setups'.
    pub fn find_setup(&self, key: u32) -> Option<usize> {
        self.setups.iter().position(|setup| setup.key() == key)
    }

    /// `0x4B57B0`: the key's setup, or setup 0 (`0x510880(0)`) when there is
    /// none.
    pub fn setup_for(&self, key: u32) -> Option<&Setup> {
        self.setups.get(self.find_setup(key).unwrap_or(0))
    }

    /// `0x5107D0`: a preset by its hash.
    pub fn preset(&self, hash: u32) -> Option<&Preset> {
        self.presets.iter().find(|preset| preset.hash == hash)
    }
}

/// The covers' tables, `MAGAZINES_FRONTEND.BIN`'s `0x30230`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Frontend {
    pub views: Vec<CoverView>,
    pub environments: Vec<CoverEnvironment>,
    pub covers: Vec<Cover>,
}

/// A cover's environment (`0x30230`, 0x18 bytes a row; N56b): its key, the
/// front end's car lights it takes (`FrontB.lzc`, `0x4A7990` to
/// `0x48A2D0`: Showroom's record 0, ElaborareGT's 8) and the name of its
/// cube, `FRONTEND\ENVMAPS\%s.BIN`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CoverEnvironment {
    pub hash: u32,
    pub lights: u32,
    pub name: String,
}

impl Frontend {
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let body = chunk(bytes, FRONTEND_CHUNK)?;
        let [views, environments, covers] = words::<3>(body, 0)?;
        let mut out = Self::default();
        for i in 0..views as usize {
            let at = 0xC + 0x38 * i;
            let [hash, flags] = words::<2>(body, at)?;
            let floats = words::<12>(body, at + 8)?.map(f32::from_bits);
            out.views.push(CoverView {
                hash,
                flags,
                floats,
            });
        }
        for i in 0..environments as usize {
            let at = 0xE0C + 0x18 * i;
            let [hash, lights] = words::<2>(body, at)?;
            let name = body.get(at + 8..at + 0x18)?;
            let stop = name.iter().position(|&b| b == 0).unwrap_or(name.len());
            out.environments.push(CoverEnvironment {
                hash,
                lights,
                name: String::from_utf8_lossy(&name[..stop]).into_owned(),
            });
        }
        for i in 0..covers as usize {
            out.covers.push(Cover {
                words: words::<26>(body, 0x110C + 0x68 * i)?,
            });
        }
        Some(out)
    }

    /// `0x510790`: the cover of a key.
    pub fn find_cover(&self, key: u32) -> Option<usize> {
        self.covers.iter().position(|cover| cover.key() == key)
    }

    /// `0x523D00`: the key's cover, or the first (`+0x443` words) when
    /// there is none.
    pub fn cover_for(&self, key: u32) -> Option<&Cover> {
        self.covers.get(self.find_cover(key).unwrap_or(0))
    }

    /// The view `0x523D00` finds by hash over the first table.
    pub fn view(&self, hash: u32) -> Option<&CoverView> {
        self.views.iter().find(|view| view.hash == hash)
    }

    pub fn environment(&self, hash: u32) -> Option<&CoverEnvironment> {
        self.environments
            .iter()
            .find(|environment| environment.hash == hash)
    }
}

// ---------------------------------------------------------------------------
// The random picks
// ---------------------------------------------------------------------------

/// `0x510680`'s five words (the screen's `+0x80`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SetupPick {
    /// The art over the viewfinder (`MagazineMast`).
    pub art: u32,
    /// The extra art (`MagazineExtra`): none in any original setup.
    pub extra: u32,
    /// The camera preset's hash and its index in the setup.
    pub camera: u32,
    pub index: u32,
    /// The effect, which `0x510800` looks up and `0x4B57B0` drops.
    pub effect: u32,
}

/// `0x510680`: a count under 2 takes the first row without a draw; the
/// cameras draw from any count but 0, the effect from any but 0.
fn under_two(count: u32, draw: &mut dyn FnMut(u32) -> u32) -> u32 {
    if count < 2 {
        0
    } else {
        draw(count)
    }
}

pub fn pick_setup(setup: &Setup, draw: &mut dyn FnMut(u32) -> u32) -> SetupPick {
    let art = setup.word(0x18 + 4 * under_two(setup.count(8), draw) as usize);
    let extra = setup.word(0x20 + 4 * under_two(setup.count(0xC), draw) as usize);
    let index = match setup.count(0x10) {
        0 => 0,
        count => draw(count),
    };
    let camera = setup.word(0x24 + 4 * index as usize);
    let effect = match setup.count(0x14) {
        0 => setup.word(0x30),
        count => setup.word(0x30 + 4 * draw(count) as usize),
    };
    SetupPick {
        art,
        extra,
        camera,
        index,
        effect,
    }
}

/// `0x510710`, Cycle Cameras: the next of the setup's cameras, round to the
/// first after the last.
pub fn next_camera(setup: &Setup, pick: &mut SetupPick) {
    let last = setup.count(0x10) as i32 - 1;
    let index = pick.index as i32;
    if index < last {
        pick.index = (index + 1) as u32;
    } else if index == last {
        pick.index = 0;
    }
    pick.camera = setup.word(0x24 + 4 * pick.index as usize);
}

/// `0x5105C0`'s six words (`0x523D00`'s `+0x54`): the four art slots
/// `0x523BC0` loads, the view and the environment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CoverPick {
    pub back: u32,
    pub mast: u32,
    pub chick: u32,
    pub extra: u32,
    pub view: u32,
    pub environment: u32,
}

/// `0x5105C0`: the art counts under 2 take the first row without a draw;
/// the view and the environment draw from any count but 0.
pub fn pick_cover(cover: &Cover, draw: &mut dyn FnMut(u32) -> u32) -> CoverPick {
    let art = |count_at: usize, rows_at: usize, draw: &mut dyn FnMut(u32) -> u32| {
        cover.word(rows_at + 4 * under_two(cover.count(count_at), draw) as usize)
    };
    let back = art(8, 0x20, draw);
    let mast = art(0xC, 0x2C, draw);
    let chick = art(0x10, 0x34, draw);
    let extra = art(0x14, 0x48, draw);
    let view = match cover.count(0x18) {
        0 => cover.word(0x54),
        count => cover.word(0x54 + 4 * draw(count) as usize),
    };
    let environment = match cover.count(0x1C) {
        0 => cover.word(0x60),
        count => cover.word(0x60 + 4 * draw(count) as usize),
    };
    CoverPick {
        back,
        mast,
        chick,
        extra,
        view,
        environment,
    }
}

// ---------------------------------------------------------------------------
// The camera
// ---------------------------------------------------------------------------

/// What `0x446400` reads of the car: its place, its orientation's forward and
/// left rows (`+0x90`) and the ground's normal under it (`0x5E7E70`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CarPose {
    pub position: [f32; 3],
    pub forward: [f32; 3],
    pub left: [f32; 3],
    pub normal: [f32; 3],
}

/// The view mover 20 commits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    pub eye: [f32; 3],
    pub target: [f32; 3],
    /// The azimuth's and the elevation's angle words.
    pub angles: [u16; 2],
    /// The elevation as stored, at least 3 degrees.
    pub pitch: f32,
    /// The field of view's word (`+0xC4`) and its degrees.
    pub lens: u16,
}

impl Shot {
    pub fn fov_degrees(&self) -> f32 {
        f32::from(self.lens) * 360.0 / 65536.0
    }
}

/// `0x43D1E0`: `a x b`.
fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        b[2] * a[1] - b[1] * a[2],
        b[0] * a[2] - b[2] * a[0],
        b[1] * a[0] - a[1] * b[0],
    ]
}

/// `0x43D010`: over its length, `[1, 0, 0]` for none.
fn normalize(v: [f32; 3]) -> [f32; 3] {
    let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if length == 0.0 {
        return [1.0, 0.0, 0.0];
    }
    let inverse = 1.0 / length;
    [inverse * v[0], v[1] * inverse, v[2] * inverse]
}

/// `0x441000` without a translation: `v` along the rows.
fn along(rows: &[[f32; 3]; 3], v: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|k| rows[0][k] * v[0] + rows[1][k] * v[1] + rows[2][k] * v[2])
}

/// Degrees to an angle word: `trunc(trunc(degrees x 65536) / 360)`, its low
/// sixteen bits.
pub fn angle_word(degrees: f32) -> u16 {
    let scaled = (f64::from(degrees) * 65536.0).trunc() as i64 as i32;
    (scaled / 360) as u16
}

/// The elevation's least (`0x787ADC`).
pub const PITCH_LEAST: f32 = 3.0;

/// `0x446400` and `0x44EF60`: the car's ground frame (its forward and left
/// flattened, the normal up, crossed and normalized), the target at the
/// preset's offset in it, the eye round the target at the azimuth in the
/// frame's plane and the elevation's sine above it, both times the
/// distance; and the lens's word. The settled push out of the world
/// (`0x444530`) is not in the port. `trig` is the paired sine and cosine of
/// an angle word (`0x43C390`, settled O5: `ai_route::sine_cosine`).
pub fn shot(preset: &Preset, car: &CarPose, trig: fn(u16) -> (f32, f32)) -> Shot {
    let f = preset.fields;
    let up = car.normal;
    let left = [car.left[0], car.left[1], 0.0];
    let forward = cross(left, up);
    let left = cross(up, forward);
    let rows = [normalize(forward), normalize(left), up];
    let offset = along(&rows, [f[3], f[4], f[5]]);
    let target: [f32; 3] = std::array::from_fn(|k| offset[k] + car.position[k]);
    let azimuth = angle_word(f[0]);
    let pitch = if f[1] < PITCH_LEAST {
        PITCH_LEAST
    } else {
        f[1]
    };
    let elevation = angle_word(pitch);
    let (sin_azimuth, cos_azimuth) = trig(azimuth);
    let (sin_elevation, _) = trig(elevation);
    let distance = f[2];
    let orbit = along(
        &rows,
        [
            cos_azimuth * distance,
            sin_azimuth * distance,
            distance * sin_elevation,
        ],
    );
    let eye: [f32; 3] = std::array::from_fn(|k| orbit[k] + target[k]);
    Shot {
        eye,
        target,
        angles: [azimuth, elevation],
        pitch,
        lens: angle_word(f[6]),
    }
}

/// The view's vertical field on the Vita for the original's `degrees` of
/// the 4:3 frame's width (ours): the original's height kept, so the
/// viewfinder, which the canvas scales by height, frames what the
/// original's does; the width widened as `0x5C7EC0` widens the game
/// camera's, as `main.rs`'s shop scenes take it.
pub fn viewfinder_fov_y(degrees: f32) -> f32 {
    let width = (degrees * 78.67 / 71.52).to_radians();
    2.0 * ((width * 0.5).tan() * 480.0 / 640.0).atan()
}

// ---------------------------------------------------------------------------
// The camera screen
// ---------------------------------------------------------------------------

/// The tabs (`0x4CEA70`'s `+0x54`, from the top).
pub const CONTROL_CAR: usize = 0;
pub const SHOW_OFF: usize = 1;
pub const CYCLE_CAMERAS: usize = 2;
pub const TAKE_PICTURE: usize = 3;

/// What the screen is doing: its callback (`+0x50`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// `0x4CEA70`: the tabs.
    Tabs,
    /// `0x4B5A70`: the player drives.
    ControlCar,
    /// `0x4B5AD0`: the openings on the d-pad.
    ShowOff,
    /// `0x4CEDC0`: the frame and the art, Accept or Back.
    Picture,
    /// The save question over the picture, Yes selected or No.
    Question { yes: bool },
    /// Yes: the picture shown with the question gone, `+0x9C` counting the
    /// updates to the capture (`0x4CF0C7..0x4CF13E`), then waiting for the
    /// save to leave (`0x4B59D0`, `0x4B5880(1)`, `0x499FA0`).
    Saving { updates: u8 },
    /// `0x499FA0`: left.
    Done,
}

/// What a press on the save question did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum QuestionPress {
    /// Still up, Yes focused or not.
    Open(bool),
    /// `0x11223344`, Button1's message.
    Yes,
    /// `0x11223345`, Button2's.
    No,
}

/// The save question both screens ask (`0x4CEE9B`, `0x55B220`): the
/// generic question (`0x558790`, `generic_dialog`) with Yes `0x88579775`
/// and No `0xBE503981`, their messages `0x11223344` and `0x11223345` and a
/// BACK message of 0. `0x54C050` plays its sounds: LEFT and RIGHT each
/// press, moving the focus with no wrap; X SELECT and the focused button's
/// message; CIRCLE BACK and the message 0, which neither screen's handler
/// takes (`0x4CEDC0`, `0x55B260`), and which the dialog's tick does not
/// act on (`0x54C0F2`), so the question stays up.
fn question_press(yes: bool, press: Press, out: &mut Vec<Effect>) -> QuestionPress {
    use crate::fe_screen_sounds::Press as P;
    use crate::generic_dialog::{Buttons, Dialog, Outcome};
    let press = match press {
        Press::Up => P::Up,
        Press::Down => P::Down,
        Press::Left => P::Left,
        Press::Right => P::Right,
        Press::Accept => P::Accept,
        Press::Back => P::Back,
    };
    let mut dialog = Dialog {
        buttons: Buttons::YES_NO,
        focus: if yes { 0 } else { 1 },
    };
    if let Some(crate::fe_screen_sounds::Sound::Menu(action, _)) = dialog.sound(press) {
        out.push(Effect::Sound(action));
    }
    match dialog.press(press) {
        Outcome::First => QuestionPress::Yes,
        Outcome::Second => QuestionPress::No,
        Outcome::Open | Outcome::Back => QuestionPress::Open(dialog.focus == 0),
    }
}

/// `0x4CF0D6`: the camera's capture on the fifth update after Yes.
pub const CAMERA_CAPTURE_UPDATE: u8 = 5;
/// `0x55B4A0`: the cover screen's on the third.
pub const COVER_CAPTURE_UPDATE: u8 = 3;

/// One update of a Yes's count: the capture asked on the `at`-th, once.
fn saving_update(updates: &mut u8, at: u8) -> bool {
    if *updates >= at {
        return false;
    }
    *updates += 1;
    *updates == at
}

/// An input, by the original's event (`0x72619778` up, `0x911C0A4B` down,
/// `0x9120409E` left, `0xB5971BF1` right, `0x406415E3` the screen's Accept,
/// `0x911AB364` back).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Up,
    Down,
    Left,
    Right,
    Accept,
    Back,
}

impl Press {
    pub fn event(self) -> u32 {
        match self {
            Press::Up => 0x7261_9778,
            Press::Down => 0x911C_0A4B,
            Press::Left => 0x9120_409E,
            Press::Right => 0xB597_1BF1,
            Press::Accept => 0x4064_15E3,
            Press::Back => 0x911A_B364,
        }
    }
}

/// The car's openings (`0x61F820`'s parts): 0 the hood, 1 the trunk, 2 and
/// 3 the doors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opening {
    Hood,
    Trunk,
    Doors,
}

impl Opening {
    /// Its sound outside the front end, a pattern of the collisions' list
    /// (`0x61F820`: the sound manager's `+0x90` other than 1): the hood's 3
    /// opening and 2 shutting, the trunk's 5 and 4, the doors' 1 and 0, the
    /// pair playing one.
    pub fn pattern(self, open: bool) -> usize {
        let shut = match self {
            Opening::Doors => 0,
            Opening::Hood => 2,
            Opening::Trunk => 4,
        };
        shut + usize::from(open)
    }
}

/// What a press asks of the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// `0x50D150`.
    Sound(Sound),
    /// `0x4B5C70` gives the player the car; `0x4B5A70` takes it back
    /// (`0x592500`, `0x5295B0`).
    Drive(bool),
    /// An opening asked open or shut (`0x61F820`, rate 1).
    Open(Opening, bool),
    /// `0x4B5EA0`: the next preset.
    NextCamera,
    /// `0x4CF460`: the frame fades in and the art loads (`0x499E60`).
    Picture,
    /// Back from the picture: the frame back to `Init`, the art let go
    /// (`0x4B5880(0)`).
    Unpicture,
    /// `0x533680`: the row complete.
    Complete,
    /// Yes on the save question: the photograph (`0x5CE510`, `0x4B59D0`).
    SavePhoto,
    /// `0x499FA0`: the openings shut, the screen gone.
    Exit,
}

/// The camera screen's state (`0x4CE770`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Camera {
    pub mode: Mode,
    pub tab: usize,
    /// `+0xE9` the hood, `+0xEA` the doors, `+0xEB` the trunk.
    pub hood: bool,
    pub doors: bool,
    pub trunk: bool,
    pub pick: SetupPick,
}

impl Camera {
    /// `0x4CE770`: Take Picture selected.
    pub fn new(pick: SetupPick) -> Self {
        Self {
            mode: Mode::Tabs,
            tab: TAKE_PICTURE,
            hood: false,
            doors: false,
            trunk: false,
            pick,
        }
    }

    /// Whether the world runs under the screen: the player's driving only
    /// (ours: `0x4302C0`, `0x5012E0` and `0x501290` hold the rest; their
    /// services are not traced).
    pub fn driving(&self) -> bool {
        self.mode == Mode::ControlCar
    }

    fn toggle(flag: &mut bool) -> bool {
        // A nonzero flag shuts, as `0x4B5AD0` tests it.
        *flag = !*flag;
        *flag
    }

    /// One press.
    pub fn press(&mut self, press: Press) -> Vec<Effect> {
        let mut out = Vec::new();
        match (self.mode, press) {
            (Mode::Tabs, Press::Up) => {
                self.tab = self.tab.saturating_sub(1);
                out.push(Effect::Sound(Sound::Up));
            }
            (Mode::Tabs, Press::Down) => {
                self.tab = (self.tab + 1).min(TAKE_PICTURE);
                out.push(Effect::Sound(Sound::Down));
            }
            (Mode::Tabs, Press::Accept) => match self.tab {
                CONTROL_CAR => {
                    // `0x499F10` shuts what is open first.
                    for (flag, opening) in [
                        (&mut self.hood, Opening::Hood),
                        (&mut self.doors, Opening::Doors),
                        (&mut self.trunk, Opening::Trunk),
                    ] {
                        if *flag {
                            *flag = false;
                            out.push(Effect::Open(opening, false));
                        }
                    }
                    out.push(Effect::Sound(Sound::Select));
                    out.push(Effect::Drive(true));
                    self.mode = Mode::ControlCar;
                }
                SHOW_OFF => self.mode = Mode::ShowOff,
                CYCLE_CAMERAS => {
                    out.push(Effect::Sound(Sound::Select));
                    out.push(Effect::NextCamera);
                }
                _ => {
                    out.push(Effect::Sound(Sound::Select));
                    out.push(Effect::Picture);
                    self.mode = Mode::Picture;
                }
            },
            (Mode::ControlCar, Press::Back) => {
                out.push(Effect::Sound(Sound::Back));
                out.push(Effect::Drive(false));
                self.mode = Mode::Tabs;
            }
            (Mode::ShowOff, Press::Up) => {
                let open = Self::toggle(&mut self.hood);
                out.push(Effect::Open(Opening::Hood, open));
            }
            (Mode::ShowOff, Press::Down) => {
                let open = Self::toggle(&mut self.trunk);
                out.push(Effect::Open(Opening::Trunk, open));
            }
            (Mode::ShowOff, Press::Left | Press::Right) => {
                let open = Self::toggle(&mut self.doors);
                out.push(Effect::Open(Opening::Doors, open));
            }
            // Back leaves the openings as they are (`0x4B5AD0`).
            (Mode::ShowOff, Press::Back) => self.mode = Mode::Tabs,
            (Mode::Picture, Press::Back) => {
                out.push(Effect::Sound(Sound::Back));
                out.push(Effect::Unpicture);
                self.mode = Mode::Tabs;
            }
            (Mode::Picture, Press::Accept) => {
                // The row complete before the question (`0x4CEDC0`), which
                // opens on No (`0x54C3D0`).
                out.push(Effect::Sound(Sound::Select));
                out.push(Effect::Complete);
                self.mode = Mode::Question { yes: false };
            }
            (Mode::Question { yes }, press) => {
                // Yes keeps the picture up for the capture (`0x4CEE11`),
                // the openings as they are; No leaves (`0x4CEDFC`).
                match question_press(yes, press, &mut out) {
                    QuestionPress::Open(yes) => self.mode = Mode::Question { yes },
                    QuestionPress::Yes => self.mode = Mode::Saving { updates: 0 },
                    QuestionPress::No => {
                        out.push(Effect::Exit);
                        self.shut_all();
                        self.mode = Mode::Done;
                    }
                }
            }
            _ => {}
        }
        out
    }

    /// One update of the screen (`0xC98356BA`): after Yes, the capture on
    /// the fifth ([`Effect::SavePhoto`]); the caller leaves once it is
    /// saved.
    pub fn update(&mut self) -> Vec<Effect> {
        let saving = match &mut self.mode {
            Mode::Saving { updates } => saving_update(updates, CAMERA_CAPTURE_UPDATE),
            _ => false,
        };
        if saving {
            vec![Effect::SavePhoto]
        } else {
            Vec::new()
        }
    }

    fn shut_all(&mut self) {
        self.hood = false;
        self.doors = false;
        self.trunk = false;
    }
}

// ---------------------------------------------------------------------------
// What each screen draws
// ---------------------------------------------------------------------------

fn set(changes: &mut Changes, hash: u32) -> &mut Change {
    changes.by_hash.entry(hash).or_default()
}

/// A label's text (`0x50C900` sets an object's label hash): the file's,
/// or `None` where it lacks the key, which leaves the package's own text as
/// the original's labels do. No English is typed in its place.
fn label(strings: &crate::language::Strings, key: u32) -> Option<String> {
    strings.get(key).map(str::to_string)
}

/// The sender's line (`0x499160`): `SENDER_LINE` ("From: %s") as
/// `0x4FFA50` reads it, the default string where a file lacks it, around
/// the drawn name (`0x537B80`).
pub fn sender_line(sender: &str, strings: &crate::language::Strings) -> String {
    crate::sms_data::format_one(strings.resolve(engage::SENDER_LINE), sender)
}

/// A button's pulse, or its fade first.
fn pulse(ms: f32) -> (u32, f32) {
    (script::HIGHLIGHT, ms.rem_euclid(script::PULSE_MS))
}

/// The resource dialog's text (`0x4991B0`, `0x514860`, `0x514910`,
/// `0x499160`): the body and subject by the type (1 a magazine photo, 2 a
/// DVD's, 3 and 4 their covers) and the sender line.
pub fn engage_text(kind: u8, sender: &str, strings: &crate::language::Strings) -> [String; 3] {
    let (body, subject) = engage::RESOURCE_KEYS
        .get(usize::from(kind).wrapping_sub(1))
        .copied()
        .unwrap_or((0, 0));
    // `0x514860`, `0x514910`: each key or the default string, in "%s".
    [
        strings.resolve(body).to_string(),
        strings.resolve(subject).to_string(),
        sender_line(sender, strings),
    ]
}

/// `UI_EngageEventDialog` as `0x4991B0` fills it for a resource: the two
/// buttons and their frames hidden, Button3 and its frame shown and faded
/// in, then pulsing, as Continue.
pub fn engage_changes(text: &[String; 3], ms: f32, strings: &crate::language::Strings) -> Changes {
    let mut changes = Changes::default();
    for hash in [
        engage::ACCEPT_FRAME,
        engage::CANCEL_FRAME,
        engage::ACCEPT,
        engage::CANCEL,
    ] {
        set(&mut changes, hash).hidden = Some(true);
    }
    set(&mut changes, engage::BODY).text = Some(text[0].clone());
    set(&mut changes, engage::SUBJECT).text = Some(text[1].clone());
    set(&mut changes, engage::SENDER).text = Some(text[2].clone());
    let third = set(&mut changes, engage::THIRD);
    third.hidden = Some(false);
    if let Some(text) = label(strings, engage::THIRD_LABEL) {
        third.text = Some(text);
    }
    for hash in [engage::THIRD_FRAME, engage::THIRD] {
        let change = set(&mut changes, hash);
        change.hidden = Some(false);
        change.script = Some(if ms < script::DIALOG_FADE_MS {
            (script::FADE_IN, ms)
        } else {
            let after = ms - script::DIALOG_FADE_MS;
            if hash == engage::THIRD {
                pulse(after)
            } else {
                (script::HIGHLIGHT, 0.0)
            }
        });
    }
    changes
}

/// The art the camera screen shows over its viewfinder: the textures by
/// hash, once loaded, and how long since they began to fade in.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Art {
    pub mast: Option<u32>,
    pub extra: Option<u32>,
    pub ms: f32,
}

/// The PC buttons' messages, the boards top to bottom (`+0xD8`..`+0xE0`;
/// a press on a shown board sends its message, `0x4CF170`, `0x49A1C0`):
/// Select's Accept on the tabs (`0x49A460`), Back while driving or showing
/// off (`0x4B5C70`, `0x4B5D80`), Back and Accept for the picture
/// (`0x4CF460`).
pub fn board_messages(mode: Mode) -> [Option<u32>; 3] {
    const ACCEPT: u32 = 0x4064_15E3;
    const BACK: u32 = 0x911A_B364;
    match mode {
        Mode::Tabs => [None, None, Some(ACCEPT)],
        Mode::ControlCar | Mode::ShowOff => [None, None, Some(BACK)],
        Mode::Picture | Mode::Question { .. } | Mode::Saving { .. } => {
            [None, Some(BACK), Some(ACCEPT)]
        }
        Mode::Done => [None, None, None],
    }
}

/// The camera screen for the front touch (`fe_touch`), as the PC's mouse
/// (`0x4CEA70`'s `0x9803F6E2`): on the tabs a tab under the finger made
/// current (`0x49A050`) and pressed (`0x52D100`, its case run), its box
/// and its text the target; a shown board's press its message, as
/// `0x4CF170`'s. Nothing under the save question, which lays out its own.
pub fn preview_touch(package: &Package, camera: &Camera) {
    use crate::feng::touch_layout::{self, Rows};
    if camera.mode == Mode::Tabs {
        let buttons = (0..4)
            .map(|tab| {
                let mut objects: Vec<usize> = preview::BOXES
                    .get(tab)
                    .copied()
                    .filter(|&index| index < package.objects.len())
                    .into_iter()
                    .collect();
                objects.extend(
                    (0..package.objects.len())
                        .filter(|&at| package.objects[at].hash == preview::TEXTS[tab]),
                );
                objects
            })
            .collect();
        touch_layout::set(
            package,
            Rows::Objects {
                focus: camera.tab,
                across: false,
                buttons,
            },
        );
    }
    if !matches!(camera.mode, Mode::Question { .. } | Mode::Saving { .. }) {
        let keys: Vec<(u32, u32)> = board_messages(camera.mode)
            .iter()
            .enumerate()
            .filter_map(|(k, message)| {
                let bits = crate::fe_touch::menu_bits((*message)?);
                Some([(preview::BOARDS[k], bits), (preview::LABELS[k], bits)])
            })
            .flatten()
            .collect();
        touch_layout::set(
            package,
            Rows::Keys {
                keys: crate::fe_touch::hash_keys(package, &keys),
            },
        );
    }
}

/// The engage dialog's Continue (Button3, its frame) and the cover's
/// (its board and label) for the front touch: the Accept.
pub fn continue_touch(package: &Package, objects: &[u32]) {
    let bits = crate::fe_touch::menu_bits(crate::fe_touch::message::PAD_ACCEPT);
    let keys: Vec<(u32, u32)> = objects.iter().map(|&hash| (hash, bits)).collect();
    crate::feng::touch_layout::set(
        package,
        crate::feng::touch_layout::Rows::Keys {
            keys: crate::fe_touch::hash_keys(package, &keys),
        },
    );
}

/// `UI_ShowCase_Preview` in its mode: `mode_ms` since the mode began,
/// `pulse_ms` the screen's clock for the selected tab's pulse.
pub fn preview_changes(
    package: &Package,
    camera: &Camera,
    art: Art,
    mode_ms: f32,
    pulse_ms: f32,
    strings: &crate::language::Strings,
) -> Changes {
    let mut changes = Changes::default();
    // The mouse's brackets and glows (`Init` chains them to `HIDE`).
    for hash in preview::BRACKETS.iter().chain(&preview::GLOWS) {
        set(&mut changes, *hash).hidden = Some(true);
    }
    let picture = matches!(
        camera.mode,
        Mode::Picture | Mode::Question { .. } | Mode::Saving { .. }
    );
    // The tabs: all four on the tabs (`0x49A460`), the mode's own alone
    // while driving or showing off (`0x49A2E0`, `0x49A3A0`), none for the
    // picture (`0x49A1F0`). The selected one pulses (ours: also the mode's
    // own while it runs).
    for tab in 0..4 {
        let shown = match camera.mode {
            Mode::Tabs => true,
            Mode::ControlCar => tab == CONTROL_CAR,
            Mode::ShowOff => tab == SHOW_OFF,
            _ => false,
        };
        let text = set(&mut changes, preview::TEXTS[tab]);
        text.hidden = Some(!shown);
        let selected = tab == camera.tab;
        text.script = Some(if selected {
            pulse(pulse_ms)
        } else {
            (script::UNHIGHLIGHT, 0.0)
        });
        if let Some(&index) = preview::BOXES.get(tab) {
            if index < package.objects.len() {
                let boxed = changes.by_index.entry(index).or_default();
                boxed.hidden = Some(!shown);
                boxed.script = Some((
                    if selected {
                        script::HIGHLIGHT
                    } else {
                        script::UNHIGHLIGHT
                    },
                    0.0,
                ));
            }
        }
    }
    // The PC buttons: Select on the tabs, Back while driving or showing off,
    // Back and Accept for the picture (`0x49A460`, `0x4B5C70`, `0x4B5D80`,
    // `0x4CF460`).
    let buttons: [Option<u32>; 3] = match camera.mode {
        Mode::Tabs => [None, None, Some(text::SELECT)],
        Mode::ControlCar | Mode::ShowOff => [None, None, Some(text::BACK)],
        Mode::Picture | Mode::Question { .. } | Mode::Saving { .. } => {
            [None, Some(text::BACK), Some(text::ACCEPT)]
        }
        Mode::Done => [None, None, None],
    };
    for (k, label) in buttons.iter().enumerate() {
        let shown = label.is_some();
        set(&mut changes, preview::BOARDS[k]).hidden = Some(!shown);
        let change = set(&mut changes, preview::LABELS[k]);
        change.hidden = Some(!shown);
        if let Some(key) = label {
            change.text = Some(strings.get(*key).map(str::to_string).unwrap_or_default());
        }
    }
    // The frame: `Init` (alpha 80) on the tabs, faded in for the picture.
    if picture {
        set(&mut changes, preview::FRAME).script =
            Some((script::FADE_IN, mode_ms.min(script::FADE_MS)));
    }
    // The art, hidden until it is loaded, then faded in (`0x499E60`, the
    // tick `0xC98356BA`).
    for (hash, texture) in [(preview::MAST, art.mast), (preview::EXTRA, art.extra)] {
        let change = set(&mut changes, hash);
        match texture.filter(|_| picture) {
            Some(texture) => {
                change.hidden = Some(false);
                change.texture = Some(texture);
                change.script = Some((script::FADE_IN, art.ms.min(script::FADE_MS)));
            }
            None => change.hidden = Some(true),
        }
    }
    changes
}

/// The save question (`0x558790` into `GenericDialog_SMALL.fng`): the body,
/// Yes and No, the selected one pulsing; the single button hidden.
pub fn question_changes(
    yes: bool,
    dvd: bool,
    pulse_ms: f32,
    strings: &crate::language::Strings,
) -> Changes {
    let mut changes = Changes::default();
    // `0x558790`: the body's key or the default string.
    set(&mut changes, question::BODY).text = Some(
        strings
            .resolve(if dvd {
                text::SAVE_DVD
            } else {
                text::SAVE_MAGAZINE
            })
            .to_string(),
    );
    set(&mut changes, question::ONE).hidden = Some(true);
    set(&mut changes, question::ONE_BOX).hidden = Some(true);
    // Yes and No as the dialog's labels (`0x54C3D0`, `0x512570`).
    for (text_hash, box_hash, key, selected) in [
        (question::YES, question::YES_BOX, text::YES, yes),
        (question::NO, question::NO_BOX, text::NO, !yes),
    ] {
        let words = label(strings, key);
        let label = set(&mut changes, text_hash);
        if words.is_some() {
            label.text = words;
        }
        label.script = Some(if selected {
            pulse(pulse_ms)
        } else {
            (script::UNHIGHLIGHT, 0.0)
        });
        set(&mut changes, box_hash).script = Some((
            if selected {
                script::HIGHLIGHT
            } else {
                script::UNHIGHLIGHT
            },
            0.0,
        ));
    }
    changes
}

/// A cover's art by slot (`0x523BC0`'s four: back, mast, chick, extra), each
/// once loaded.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CoverArt {
    pub back: Option<u32>,
    pub mast: Option<u32>,
    pub chick: Option<u32>,
    pub extra: Option<u32>,
}

/// The cover screen (`UI_MagazineReward`, handler `0x55B260`): its Accept
/// asks the save question (`0x55B220`); Yes counts `+0x74` to the capture
/// on the third update (`0x55B4A0..0x55B4F9`) and leaves once it is saved,
/// as No leaves (`0x54B090`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CoverMode {
    #[default]
    Reward,
    Question {
        yes: bool,
    },
    Saving {
        updates: u8,
    },
}

impl CoverMode {
    /// One press: whether to leave.
    pub fn press(&mut self, press: Press) -> Vec<Effect> {
        let mut out = Vec::new();
        match (*self, press) {
            // `0x55B2FE`: Accept asks with no sound of its own (`0x55B220`),
            // the question opening on No (`0x54C3D0`); BACK is not taken.
            (CoverMode::Reward, Press::Accept) => *self = CoverMode::Question { yes: false },
            (CoverMode::Question { yes }, press) => match question_press(yes, press, &mut out) {
                QuestionPress::Open(yes) => *self = CoverMode::Question { yes },
                // `0x55B2A1`: `+0x74` counts to the capture.
                QuestionPress::Yes => *self = CoverMode::Saving { updates: 0 },
                // `0x55B297`: `0x54B090`, back to the world.
                QuestionPress::No => out.push(Effect::Exit),
            },
            _ => {}
        }
        out
    }

    /// One update: the capture on the third after Yes.
    pub fn update(&mut self) -> Vec<Effect> {
        let saving = match self {
            CoverMode::Saving { updates } => saving_update(updates, COVER_CAPTURE_UPDATE),
            _ => false,
        };
        if saving {
            vec![Effect::SavePhoto]
        } else {
            Vec::new()
        }
    }
}

/// `UI_MagazineReward` over the car: the three slots over it, the PC button
/// as Continue pulsing (`0x495460`); the console's prompts and the mouse's
/// glow hidden. Slots 1 and 3 are `MagazineMast` and `MagazineExtra` as the
/// camera's tick names them (`0x4CEDC0`); 2 as `MagazineChick` is inferred.
pub fn reward_changes(
    art: &CoverArt,
    pulse_ms: f32,
    strings: &crate::language::Strings,
) -> Changes {
    let mut changes = Changes::default();
    for (hash, texture) in [
        (reward::MAST, art.mast),
        (reward::CHICK, art.chick),
        (reward::EXTRA, art.extra),
    ] {
        let change = set(&mut changes, hash);
        match texture {
            Some(texture) => change.texture = Some(texture),
            None => change.hidden = Some(true),
        }
    }
    for hash in reward::PROMPTS.iter().chain([&reward::GLOW]) {
        set(&mut changes, *hash).hidden = Some(true);
    }
    let words = label(strings, text::CONTINUE);
    let label = set(&mut changes, reward::LABEL);
    if words.is_some() {
        label.text = words;
    }
    label.hidden = Some(false);
    set(&mut changes, reward::BOARD).script =
        Some((script::INIT_PULSE, pulse_ms.rem_euclid(script::PULSE_MS)));
    changes
}

/// `UI_MagazineBack`: the back art, slot 0 (inferred), behind the car.
pub fn back_changes(art: &CoverArt) -> Changes {
    let mut changes = Changes::default();
    let change = set(&mut changes, reward::BACK);
    match art.back {
        Some(texture) => change.texture = Some(texture),
        None => change.hidden = Some(true),
    }
    // Its console prompts, as the reward's.
    for hash in &reward::PROMPTS {
        set(&mut changes, *hash).hidden = Some(true);
    }
    changes
}

// ---------------------------------------------------------------------------
// A cover's view, placed at the car
// ---------------------------------------------------------------------------

/// Where the garage puts its car (`garage_camera::CAR_SPOT`), which a
/// cover's view looks at.
const CAR_SPOT: [f32; 2] = [0.0, 5.4];

/// A cover's view in the world (ours: the original turns its front end
/// garage's car to the turntable and keeps the set; the port keeps the car
/// where it stands and turns the set about it): the garage's frame put on
/// the car, its car spot on the car, turned so the car's heading is the
/// turntable's, its floor the ground under the car. The eye, the look-at
/// and the field of view, degrees.
pub fn cover_camera(
    view: &CoverView,
    car: [f32; 3],
    heading: f32,
    ground: f32,
) -> ([f32; 3], [f32; 3], f32) {
    let turn = heading - view.turntable().to_radians();
    let (sin, cos) = turn.sin_cos();
    let place = |p: [f32; 3]| {
        let (x, y) = (p[0] - CAR_SPOT[0], p[1] - CAR_SPOT[1]);
        [
            car[0] + cos * x - sin * y,
            car[1] + sin * x + cos * y,
            ground + p[2],
        ]
    };
    (place(view.eye()), place(view.look()), view.fov())
}

/// `0x444DE0`'s basis for a cover's view, in the set: forward from the eye
/// to the look-at, right the up seed `(0, 0, -1)` crossed with it, down
/// forward crossed with right (the view's y runs down the screen), right and
/// down turned about forward by the roll when it is above `1e-5` degrees.
/// `[right, down, forward]`.
pub fn cover_basis(view: &CoverView) -> [[f32; 3]; 3] {
    let normal = |v: [f32; 3]| {
        let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-12);
        [v[0] / length, v[1] / length, v[2] / length]
    };
    let cross = |a: [f32; 3], b: [f32; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let (look, eye) = (view.look(), view.eye());
    let forward = normal([look[0] - eye[0], look[1] - eye[1], look[2] - eye[2]]);
    let right = normal(cross([0.0, 0.0, -1.0], forward));
    let down = cross(forward, right);
    if view.roll() <= 1e-5 {
        return [right, down, forward];
    }
    // Rodrigues about the forward axis, which is square to both.
    let (sin, cos) = view.roll().to_radians().sin_cos();
    let turn = |v: [f32; 3]| {
        let k = cross(forward, v);
        [
            v[0] * cos + k[0] * sin,
            v[1] * cos + k[1] * sin,
            v[2] * cos + k[2] * sin,
        ]
    };
    [turn(right), turn(down), forward]
}

/// The cover view's up in the world (ours, as `cover_camera` places the set
/// on the car): the basis's down reversed, turned with the set.
pub fn cover_up(view: &CoverView, heading: f32) -> [f32; 3] {
    let [_, down, _] = cover_basis(view);
    let (sin, cos) = (heading - view.turntable().to_radians()).sin_cos();
    let up = [-down[0], -down[1], -down[2]];
    [cos * up[0] - sin * up[1], sin * up[0] + cos * up[1], up[2]]
}

/// The front wheels' angle the cover turns them to (`0x4A6E8B`): the
/// degrees as the original's 16-bit angle, `trunc(degrees * 65536) / 360`
/// rounded down, in radians.
pub fn cover_wheel_angle(view: &CoverView) -> f32 {
    cover_wheel_word(view.steering()) as f32 * std::f32::consts::TAU / 65536.0
}

fn cover_wheel_word(degrees: f32) -> i64 {
    ((f64::from(degrees) * 65536.0).trunc() as i64).div_euclid(360)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::feng::feng_hash;

    const ROOT: &str = "../nfsu2";

    /// The camera screen's whole run: the reward was paid on entry, Accept
    /// on the picture completes before the question, and either answer
    /// leaves with the openings shut; Back from the picture returns to the
    /// tabs, and the d-pad on the tabs never leaves 0..3.
    #[test]
    fn a_shot_completes_before_the_question() {
        let mut camera = Camera::new(SetupPick::default());
        assert_eq!(camera.tab, TAKE_PICTURE);
        assert!(camera
            .press(Press::Down)
            .contains(&Effect::Sound(Sound::Down)));
        assert_eq!(camera.tab, TAKE_PICTURE);
        assert!(camera.press(Press::Back).is_empty(), "no back on the tabs");
        camera.tab = SHOW_OFF;
        camera.press(Press::Accept);
        camera.press(Press::Up);
        assert!(camera.hood);
        camera.press(Press::Back);
        assert_eq!(camera.mode, Mode::Tabs);
        assert!(camera.hood, "Back leaves the hood open");
        camera.tab = TAKE_PICTURE;
        assert!(camera.press(Press::Accept).contains(&Effect::Picture));
        assert!(camera.press(Press::Back).contains(&Effect::Unpicture));
        assert_eq!(camera.mode, Mode::Tabs);
        camera.press(Press::Accept);
        let effects = camera.press(Press::Accept);
        assert_eq!(effects, [Effect::Sound(Sound::Select), Effect::Complete]);
        // The question opens on No (`0x54C3D0`); LEFT and RIGHT sound on
        // every press, with no wrap; CIRCLE plays BACK and stays.
        assert_eq!(camera.mode, Mode::Question { yes: false });
        assert_eq!(camera.press(Press::Left), [Effect::Sound(Sound::Left)]);
        assert_eq!(camera.mode, Mode::Question { yes: true });
        assert_eq!(camera.press(Press::Right), [Effect::Sound(Sound::Right)]);
        assert_eq!(camera.press(Press::Right), [Effect::Sound(Sound::Right)]);
        assert_eq!(camera.mode, Mode::Question { yes: false });
        assert!(camera.press(Press::Up).is_empty());
        assert_eq!(camera.press(Press::Back), [Effect::Sound(Sound::Back)]);
        assert_eq!(camera.mode, Mode::Question { yes: false });
        assert_eq!(
            camera.press(Press::Accept),
            [Effect::Sound(Sound::Select), Effect::Exit]
        );
        assert_eq!(camera.mode, Mode::Done);
        assert!(!camera.hood);
        // Yes keeps the picture, the hood as it was, and asks the capture
        // on the fifth update, once.
        let mut camera = Camera::new(SetupPick::default());
        camera.hood = true;
        camera.mode = Mode::Question { yes: true };
        assert_eq!(camera.press(Press::Accept), [Effect::Sound(Sound::Select)]);
        assert_eq!(camera.mode, Mode::Saving { updates: 0 });
        for _ in 1..CAMERA_CAPTURE_UPDATE {
            assert!(camera.update().is_empty());
        }
        assert_eq!(camera.update(), [Effect::SavePhoto]);
        assert!(camera.update().is_empty());
        assert!(camera.hood && camera.press(Press::Back).is_empty());
        // The cover's question: Accept asks, No leaves, Yes captures on the
        // third update.
        let mut cover = CoverMode::default();
        assert!(
            cover.press(Press::Back).is_empty(),
            "the cover takes no BACK"
        );
        assert!(cover.press(Press::Accept).is_empty());
        assert_eq!(cover, CoverMode::Question { yes: false });
        assert_eq!(cover.press(Press::Back), [Effect::Sound(Sound::Back)]);
        assert_eq!(cover, CoverMode::Question { yes: false });
        assert_eq!(
            cover.press(Press::Accept),
            [Effect::Sound(Sound::Select), Effect::Exit]
        );
        let mut cover = CoverMode::Question { yes: false };
        assert_eq!(cover.press(Press::Left), [Effect::Sound(Sound::Left)]);
        assert_eq!(cover.press(Press::Accept), [Effect::Sound(Sound::Select)]);
        assert!(cover.update().is_empty() && cover.update().is_empty());
        assert_eq!(cover.update(), [Effect::SavePhoto]);
        assert!(cover.update().is_empty());
        // Control Car shuts what was open and hands the car over.
        let mut camera = Camera::new(SetupPick::default());
        camera.trunk = true;
        camera.tab = CONTROL_CAR;
        let effects = camera.press(Press::Accept);
        assert!(effects.contains(&Effect::Open(Opening::Trunk, false)));
        assert!(effects.contains(&Effect::Drive(true)));
        assert!(camera.driving());
        assert!(camera.press(Press::Back).contains(&Effect::Drive(false)));
    }

    /// The dialog's body, subject and sender for the two kinds the career
    /// uses, as `objective_dialogue::event_display` keys them.
    #[test]
    fn the_dialog_says_what_the_original_does() {
        let Ok(english) = std::fs::read(format!("{ROOT}/LANGUAGES/English.bin")) else {
            return;
        };
        let strings = crate::language::Strings::parse(&english);
        let [body, subject, from] = engage_text(2, "Simon", &strings);
        assert_eq!(
            body,
            "You can now take a photo of your car and get on the cover of a DVD."
        );
        assert_eq!(subject, "Subject: Take Photo For DVD Cover");
        assert_eq!(from, "From: Simon");
        let [body, subject, _] = engage_text(4, "Ryan", &strings);
        assert_eq!(
            body,
            "You made it on to the cover of a DVD. Go check it out!"
        );
        assert_eq!(subject, "Subject: View Your DVD Cover");
        // The names: `0x4FE970`'s table, a draw of 53.
        let mut asked = 0;
        assert_eq!(
            sender(&mut |n| {
                asked = n;
                38
            }),
            "Simon"
        );
        assert_eq!(asked, 53);
    }

    /// The copied keys are N14's.
    #[test]
    fn the_copied_keys_are_the_task_modules() {
        use crate::objective_dialogue as d;
        assert_eq!(
            [
                engage::ACCEPT,
                engage::CANCEL,
                engage::THIRD,
                engage::BODY,
                engage::SUBJECT,
                engage::SENDER,
                engage::THIRD_LABEL,
                engage::SENDER_LINE
            ],
            [
                d::ACCEPT,
                d::CANCEL,
                d::THIRD,
                d::BODY,
                d::SUBJECT,
                d::SENDER,
                d::THIRD_LABEL,
                d::SENDER_LINE
            ]
        );
        assert_eq!(engage::RESOURCE_KEYS, crate::reward_choices::RESOURCE_KEYS);
    }

    /// The packages hold every object the screens write.
    #[test]
    fn the_screens_objects_are_in_the_packages() {
        let read = |name: &str| {
            let raw = std::fs::read(format!("{ROOT}/{name}")).ok()?;
            Some(if raw.starts_with(b"JDLZ") {
                gizmo_nfs::compression::decompress(&raw).ok()?
            } else {
                raw
            })
        };
        let (Some(common), Some(frontb)) =
            (read("GLOBAL/InGameCommon.bun"), read("FRONTEND/FrontB.lzc"))
        else {
            return;
        };
        let package = |bundle: &[u8], name: &str| {
            let (_, body) = crate::feng::packages(bundle)
                .into_iter()
                .find(|(each, _)| each.eq_ignore_ascii_case(name))
                .unwrap();
            Package::parse(&body)
        };
        let has = |package: &Package, hash: u32| package.objects.iter().any(|o| o.hash == hash);
        let dialog = package(&common, ENGAGE_PACKAGE);
        for hash in [
            engage::ACCEPT,
            engage::CANCEL,
            engage::THIRD,
            engage::BODY,
            engage::SUBJECT,
            engage::SENDER,
            engage::ACCEPT_FRAME,
            engage::CANCEL_FRAME,
            engage::THIRD_FRAME,
        ] {
            assert!(has(&dialog, hash), "{hash:08X}");
        }
        let screen = package(&common, PREVIEW_PACKAGE);
        assert_eq!(screen.objects.len(), 83);
        for hash in preview::TEXTS
            .iter()
            .chain(&preview::BRACKETS)
            .chain(&preview::LABELS)
            .chain(&preview::BOARDS)
            .chain(&preview::GLOWS)
            .chain(&[preview::FRAME, preview::MAST, preview::EXTRA])
        {
            assert!(has(&screen, *hash), "{hash:08X}");
        }
        // The boxes by index: the tabs' four, `0xC2EA8DE7` to `0xC2EA8DEA`.
        for (tab, &index) in preview::BOXES.iter().enumerate() {
            assert_eq!(screen.objects[index].hash, 0xC2EA_8DE7 + tab as u32);
        }
        assert_eq!(feng_hash("MagazineMast"), preview::MAST);
        assert_eq!(feng_hash("MagazineExtra"), preview::EXTRA);
        assert_eq!(feng_hash("MagazineChick"), reward::CHICK);
        assert_eq!(feng_hash("MagazineBack"), reward::BACK);
        let cover = package(&frontb, REWARD_PACKAGE);
        for hash in [
            reward::MAST,
            reward::CHICK,
            reward::EXTRA,
            reward::LABEL,
            reward::BOARD,
            reward::GLOW,
        ]
        .iter()
        .chain(&reward::PROMPTS)
        {
            assert!(has(&cover, *hash), "{hash:08X}");
        }
        assert!(has(&package(&frontb, BACK_PACKAGE), reward::BACK));
        let small = package(&frontb, QUESTION_PACKAGE);
        for hash in [
            question::BODY,
            question::YES,
            question::NO,
            question::YES_BOX,
            question::NO_BOX,
            question::ONE,
            question::ONE_BOX,
        ] {
            assert!(has(&small, hash), "{hash:08X}");
        }
    }

    /// A cover's view at the car: the car's own place is the view's car
    /// spot, and turning the car turns the eye with it.
    #[test]
    fn a_cover_view_turns_with_the_car() {
        let view = CoverView {
            hash: 0,
            flags: 0,
            floats: [
                90.0, 21.0, 28.5, 0.0, 5.4, 0.6, 0.0, -4.0, 1.4, 0.0, 0.0, 0.0,
            ],
        };
        let (eye, look, fov) = cover_camera(&view, [10.0, 20.0, 3.0], 90f32.to_radians(), 2.0);
        assert!((look[0] - 10.0).abs() < 1e-4 && (look[1] - 20.0).abs() < 1e-4);
        assert!((look[2] - 2.6).abs() < 1e-4);
        assert!((eye[0] - 10.0).abs() < 1e-4 && (eye[1] - 10.6).abs() < 1e-4);
        assert_eq!(fov, 28.5);
        let (eye, _, _) = cover_camera(&view, [10.0, 20.0, 3.0], 180f32.to_radians(), 2.0);
        assert!((eye[0] - 19.4).abs() < 1e-4 && (eye[1] - 20.0).abs() < 1e-4);
    }

    /// Before and after the screens drew the rest (`feng::rest_check`):
    /// the dialog, the camera screen in each mode, the question and the
    /// cover draw differently only where the rest moves or hides as the
    /// PC's and the code does not show.
    #[test]
    fn the_screens_draw_the_rest() {
        use crate::feng::rest_check::{fonts_and_strings, package, unexplained};
        let Some((fonts, strings)) = fonts_and_strings() else {
            return;
        };
        let mut failures = Vec::new();
        let mut check = |bundle: &str, name: &str, changes: &dyn Fn(&Package) -> Changes| {
            let package = package(bundle, name).expect(name);
            failures.extend(unexplained(
                &package,
                &changes(&package),
                &fonts,
                &strings,
                &[],
            ));
        };
        let text = engage_text(1, "Rachel", &strings);
        for ms in [0.0, 150.0, 2_000.0] {
            check("GLOBAL/InGameCommon.bun", ENGAGE_PACKAGE, &|_| {
                engage_changes(&text, ms, &strings)
            });
        }
        let modes = [
            Mode::Tabs,
            Mode::ControlCar,
            Mode::ShowOff,
            Mode::Picture,
            Mode::Question { yes: true },
        ];
        for mode in modes {
            let camera = Camera {
                mode,
                ..Camera::new(SetupPick::default())
            };
            let art = Art {
                mast: Some(feng_hash("UI_ICON_DEBUG")),
                extra: None,
                ms: 1_000.0,
            };
            check("GLOBAL/InGameCommon.bun", PREVIEW_PACKAGE, &|package| {
                preview_changes(package, &camera, art, 1_000.0, 500.0, &strings)
            });
        }
        for yes in [true, false] {
            check("FRONTEND/FrontB.lzc", QUESTION_PACKAGE, &|_| {
                question_changes(yes, false, 500.0, &strings)
            });
        }
        let art = CoverArt {
            back: Some(feng_hash("UI_ICON_DEBUG")),
            mast: Some(feng_hash("UI_ICON_DEBUG")),
            chick: None,
            extra: None,
        };
        check("FRONTEND/FrontB.lzc", REWARD_PACKAGE, &|_| {
            reward_changes(&art, 500.0, &strings)
        });
        check("FRONTEND/FrontB.lzc", BACK_PACKAGE, &|_| back_changes(&art));
        assert!(failures.is_empty(), "{failures:#?}");
    }
}
