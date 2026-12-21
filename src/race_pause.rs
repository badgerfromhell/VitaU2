//! A race's pause (`tools/research-run44/MENUS.md` 1.1, round 8 of the
//! front end's canon rounds, `tools/research-fesounds/TABLE.md`): the same
//! screen as free roam's, `UI_Pause.fng` out of `GLOBAL/InGameCommon.bun`,
//! its icon scroller (`0x552330`, horizontal, FENG.md 3.1) filled by the
//! race builder `0x4C2BD0`, which the screen's set-up `0x4D9300` calls in
//! place of free roam's `0x4C2900` while a race runs (`0x89E7B0` not 0).
//! The header is free roam's, `PAUSE_TITLE` "Pause" (`0x4D9300`).
//!
//! **The rows** ([`rows`]), in the builder's order, each
//! `0x51F670(icon, label, 0)` with a vtable whose slot 1 is its action:
//!
//! | Row | Icon, label | Shown when | Action |
//! |---|---|---|---|
//! | Return to World Map | `INGAME_ICON_WORLD_MAP`, `UI_PAUSE_WORLD_MAP` | the career (`0x850078` 1) and `0x85BA67`, set by the crib map's start (`0x5325E0`) and cleared by every race start after it (`0x5322E0`, a Restart's too) | `0x4C2560`: asks |
//! | Resume Race | `INGAME_ICON_RESUME_RACE`, `MU_PAUSE_RESUME_RACE` | always | `0x4C24C0`: `0x5F4240(1)`, the pause closed |
//! | Restart | `INGAME_ICON_RESTART_RACE`, `MU_PAUSE_RESTART` | not an outrun (`0x89E7B0` 7) nor online | `0x4C25D0`: asks |
//! | Return to Explore Mode | `INGAME_ICON_EXPLORE`, `UI_PAUSE_QUIT_TO_FREE_ROAM` | the career, not an outrun | `0x4C2780`: asks |
//! | Options | `INGAME_ICON_OPTIONS`, `MU_PAUSE_OPTIONS` | `0x4A7BF0`: the pausing pad's player, the first | `0x4C2700`: `UI_PauseOptionsMain.fng` |
//! | Replay | `INGAME_ICON_REPLAY`, `MU_PAUSE_REPLAY` | not session 4 nor online; greyed (`+0x20`) unless [`replay_live`] (`0x4C2640`), an outrun's always (nothing recorded, `replay::recorder_arms`) | `0x4C26B0`: `ui_ReplayControl.fng` when [`replay_live`] (`replay_pause`) |
//! | Quit to Main Menu | `INGAME_ICON_QUIT_TO_FE`, `MU_PAUSE_QUIT_TO_FE` | always | `0x4C2820`: asks |
//!
//! **The questions** ([`Ask`]): `0x558790` into `UI_InGameDialog.fng`, OK
//! (`0x639`) sending the row's message and Cancel (`0x541389E5`) and BACK
//! `0xB4623F67`, opening on Cancel (`0x52CE40` on Button2, as every
//! two-button dialog), the pause dimmed under it (`0x96DDA9E6`). Each body
//! has two forms: paused while racing (the race flow `[0x8900D8]` in state
//! 6 entered from state 4, `+0x24`) with "All unsaved race progress will be
//! lost.", and the short one otherwise; the port's race pause opens only
//! while racing ([`Ask::body`]). Free roam's Quit to Main Menu (`0x4C2900`'s
//! last row) is the same row and question, its pause entered from the same
//! state (the flow's state 4 is the world's, raced or not), so its body is
//! the long one too. `UI_Pause`'s handler `0x4C2170` answers
//! OK: World Map `0x33C42E03` -> `0x4A7CC0` (the crib, `UI_CareerCrib.fng`,
//! the world left), Restart `0xE1A57D51` -> `0x5F4240(3)`, Explore
//! `0x451E768E` -> `0x5F41E0(0xB)` (the race dropped, `0x89E7B0` 0, no
//! post), Quit `0x30ED2368` -> `0x4A7CF0` (the main menu, `0x502FF0(0)`).
//!
//! An online race ([`Gate::online`], the port's LAN races, item 203) shows
//! no Restart nor Replay, as the table says, and the career's rows are
//! never its: Resume Race, Options, Quit to Main Menu. Its pause holds
//! nothing: the PC's network game never pauses the simulation, the race
//! and its clock going on under the menu. The Replay row
//! plays the race's recording from the pause (`replay_pause`), back to the
//! pause with the race as it was.
//!
//! **The greyed Replay** ([`greyed`]): `0x4C2640` builds the row with its
//! greyed byte (`+0x20`, which `0x51F670` clears for every other row) set
//! unless [`replay_live`] holds as the pause opens, so a race paused with
//! nothing recorded (no `INSTANT_REPLAY` held, `+0xB8` 0, or no recorder)
//! or a load in flight shows it at alpha 150 (`0x51FD60`), the cursor and a
//! tap passing over it (`0x52F840`, the list's `+0x30` 0), as free roam's.
//! `0x4C26B0` reads the gate again on Accept, so a row live at the opening
//! still refuses while a load runs.

use crate::feng::Changes;
use crate::language::Strings;

/// The screen, `GLOBAL/InGameCommon.bun`'s (stored as `UI_pause.fng`).
pub const PACKAGE: &str = "UI_Pause.fng";
/// The questions' dialog (`0x795000`), `InGameCommon.bun`'s too.
pub const DIALOG: &str = "UI_InGameDialog.fng";

/// `0x850078`: the career's session.
pub const CAREER_SESSION: u32 = 1;
/// `0x850078` 4, the session without a Replay row (`0x4C2BD0`).
pub const NO_REPLAY_SESSION: u32 = 4;

/// One of the race pause's rows, in `0x4C2BD0`'s order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    WorldMap,
    Resume,
    Restart,
    Explore,
    Options,
    Replay,
    Quit,
}

impl Row {
    pub const ALL: [Row; 7] = [
        Row::WorldMap,
        Row::Resume,
        Row::Restart,
        Row::Explore,
        Row::Options,
        Row::Replay,
        Row::Quit,
    ];

    /// The icon's name; its hash is what `0x4C2BD0` pushes.
    pub fn icon_name(self) -> &'static str {
        match self {
            Row::WorldMap => "INGAME_ICON_WORLD_MAP",
            Row::Resume => "INGAME_ICON_RESUME_RACE",
            Row::Restart => "INGAME_ICON_RESTART_RACE",
            Row::Explore => "INGAME_ICON_EXPLORE",
            Row::Options => "INGAME_ICON_OPTIONS",
            Row::Replay => "INGAME_ICON_REPLAY",
            Row::Quit => "INGAME_ICON_QUIT_TO_FE",
        }
    }

    /// The icon, a 128 x 64 texture of `InGameCommon.bun`'s pack.
    pub fn icon(self) -> u32 {
        match self {
            Row::WorldMap => 0x3109_913C,
            Row::Resume => 0x12BB_5EA2,
            Row::Restart => 0xB295_A6B6,
            Row::Explore => 0x62AA_0DF6,
            Row::Options => 0x520D_E4E3,
            Row::Replay => 0x84D1_D864,
            Row::Quit => 0x4C9E_34E6,
        }
    }

    /// The label's key in the language file.
    pub fn label(self) -> u32 {
        match self {
            Row::WorldMap => 0x5E67_0A9E,
            Row::Resume => 0xF660_1088,
            Row::Restart => 0x8083_3FC2,
            Row::Explore => 0xDB4E_3C0D,
            Row::Options => 0xB349_93C9,
            Row::Replay => 0x7840_428A,
            Row::Quit => 0xC7E1_420C,
        }
    }

    /// The label in `strings`: the icon option's (`0x51F670`, pushed in
    /// `0x4C2C20`'s builders), drawn on `ICON_TITLE` by its hash, the
    /// package's own where a file lacks it, for which the row takes
    /// nothing.
    pub fn text(self, strings: &Strings) -> String {
        strings.get(self.label()).unwrap_or_default().to_string()
    }

    /// What the row's vtable slot 1 does on Accept (`0x0C407210`).
    pub fn action(self) -> Action {
        match self {
            Row::WorldMap => Action::Ask(Ask::WorldMap),
            Row::Resume => Action::Resume,
            Row::Restart => Action::Ask(Ask::Restart),
            Row::Explore => Action::Ask(Ask::Explore),
            Row::Options => Action::Options,
            Row::Replay => Action::Replay,
            Row::Quit => Action::Ask(Ask::Quit),
        }
    }
}

/// A row's action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// `0x5F4240(1)`: the pause closed, the race on.
    Resume,
    /// `0x558790`: a question first.
    Ask(Ask),
    /// `UI_PauseOptionsMain.fng` (`0x537980` with `0x79071C`): the pause's
    /// Options, back to the race pause.
    Options,
    /// `ui_ReplayControl.fng` (`0x7954F8`).
    Replay,
}

/// What `0x4C2BD0` reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gate {
    /// `0x850078`: 1 the career, 2 a Quick Race.
    pub session: u32,
    /// `0x85BA67`: the race started from the crib's World Map and not
    /// restarted since.
    pub world_map: bool,
    /// `0x89E7B0` 7.
    pub outrun: bool,
    /// An online race (`0x850078` 8, ours a LAN race): no Restart nor
    /// Replay.
    pub online: bool,
}

/// `0x4C2640`'s gate, which `0x4C26B0` reads again on Accept: the
/// recorder running (`[0x8650B8]+0x50EC`), an `INSTANT_REPLAY` held
/// (`+0xB8` above 0) and no load in flight on the streamer (`0x88F1A8`).
/// Otherwise the row is greyed and refuses.
pub fn replay_live(recording: bool, instants: i32, loading: bool) -> bool {
    recording && instants > 0 && !loading
}

/// The greyed byte (`+0x20`) of each of `rows` as `0x4C2BD0` builds
/// them: the Replay's set by `0x4C2640` unless `replay_live` (the gate
/// as the pause opens, [`replay_live`]); every other row's cleared by
/// `0x51F670`.
pub fn greyed(rows: &[Row], replay_live: bool) -> Vec<bool> {
    rows.iter()
        .map(|&row| row == Row::Replay && !replay_live)
        .collect()
}

/// `0x4C2BD0`'s rows for `gate`, in its order (at most seven).
pub fn rows(gate: &Gate) -> Vec<Row> {
    let career = gate.session == CAREER_SESSION;
    let mut rows = Vec::with_capacity(7);
    if career && gate.world_map {
        rows.push(Row::WorldMap);
    }
    rows.push(Row::Resume);
    if !gate.outrun && !gate.online {
        rows.push(Row::Restart);
    }
    if career && !gate.outrun && !gate.online {
        rows.push(Row::Explore);
    }
    // `0x4A7BF0`: the pausing pad's player; the Vita's one player.
    rows.push(Row::Options);
    if gate.session != NO_REPLAY_SESSION && !gate.online {
        rows.push(Row::Replay);
    }
    rows.push(Row::Quit);
    rows
}

/// A row's question (`0x558790`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    WorldMap,
    Restart,
    Explore,
    Quit,
}

impl Ask {
    /// The body: `racing` the pause entered from the race flow's racing
    /// state (`[0x8900D8]` 6, `+0x24` 4), `session` `0x850078`.
    pub fn body(self, racing: bool, session: u32) -> u32 {
        match (self, racing) {
            (Ask::WorldMap, true) => 0xE761_C8B8,
            (Ask::WorldMap, false) => 0x33C4_2E03,
            (Ask::Restart, true) => 0xAA50_AA02,
            (Ask::Restart, false) => 0x0972_A44B,
            (Ask::Explore, true) => 0x07CD_17B0,
            (Ask::Explore, false) => 0x60B4_2AFB,
            (Ask::Quit, true) => 0xE15B_558A,
            (Ask::Quit, false) if session == CAREER_SESSION => 0x6F47_96A6,
            (Ask::Quit, false) => 0x30ED_2368,
        }
    }

    /// The message OK sends, which `0x4C2170` answers.
    pub fn yes(self) -> u32 {
        match self {
            Ask::WorldMap => 0x33C4_2E03,
            Ask::Restart => 0xE1A5_7D51,
            Ask::Explore => 0x451E_768E,
            Ask::Quit => 0x30ED_2368,
        }
    }
}

/// The dialog's buttons (`0x558790`'s third and fourth arguments).
pub const OK_TEXT: u32 = 0x0000_0639;
pub const CANCEL_TEXT: u32 = 0x5413_89E5;
/// What Cancel and BACK send (`0xB4623F67`): the pause back, undimmed.
pub const CANCEL: u32 = 0xB462_3F67;

/// A question up over the race pause: which, and OK focused or Cancel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Question {
    pub ask: Ask,
    pub ok: bool,
}

/// What a press on the question did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// Still up.
    Open,
    /// OK: the row's message sent.
    Yes(Ask),
    /// Cancel or BACK: the pause back.
    No,
}

impl Question {
    /// Opened on Cancel (`0x52CE40` on Button2).
    pub fn open(ask: Ask) -> Question {
        Question { ask, ok: false }
    }

    /// The dialog's handler `0x54C050`: LEFT and RIGHT between OK and
    /// Cancel with no wrap, Accept the focused one, BACK Cancel.
    pub fn press(&mut self, press: crate::fe_screen_sounds::Press) -> Answer {
        use crate::fe_screen_sounds::Press;
        match press {
            Press::Left => self.ok = true,
            Press::Right => self.ok = false,
            Press::Accept if self.ok => return Answer::Yes(self.ask),
            Press::Accept | Press::Back => return Answer::No,
            _ => {}
        }
        Answer::Open
    }
}

/// The dialog's changes (`0x54C3D0` with two buttons): the body,
/// Button1 OK and Button2 Cancel, Button3 hidden, the focused one
/// highlighted and pulsing; the title the package's own.
pub fn dialog_changes(
    question: Question,
    racing: bool,
    session: u32,
    pulse_ms: f32,
    strings: &Strings,
) -> Changes {
    use crate::photo_shoot::question as q;
    use crate::photo_shoot::script::{HIGHLIGHT, PULSE_MS, UNHIGHLIGHT};
    let mut changes = Changes::default();
    let ask = question.ask;
    // The body through `0x558790`, the default string where a file lacks
    // it (`0x5587A3`); OK and Cancel its labels (`0x54C3D0`, `0x495460`,
    // `0x50C900`), the package's own text where a file lacks one.
    changes.by_hash.entry(q::BODY).or_default().text =
        Some(strings.resolve(ask.body(racing, session)).to_string());
    changes.by_hash.entry(q::ONE).or_default().hidden = Some(true);
    changes.by_hash.entry(q::ONE_BOX).or_default().hidden = Some(true);
    for (text_hash, box_hash, key, focused) in [
        (q::YES, q::YES_BOX, OK_TEXT, question.ok),
        (q::NO, q::NO_BOX, CANCEL_TEXT, !question.ok),
    ] {
        let label = changes.by_hash.entry(text_hash).or_default();
        label.text = strings.get(key).map(str::to_string);
        label.script = Some(if focused {
            (HIGHLIGHT, pulse_ms.rem_euclid(PULSE_MS))
        } else {
            (UNHIGHLIGHT, 0.0)
        });
        changes.by_hash.entry(box_hash).or_default().script =
            Some((if focused { HIGHLIGHT } else { UNHIGHLIGHT }, 0.0));
    }
    changes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rows_by_session_and_race() {
        let career = Gate {
            session: CAREER_SESSION,
            world_map: false,
            outrun: false,
            online: false,
        };
        assert_eq!(
            rows(&career),
            [
                Row::Resume,
                Row::Restart,
                Row::Explore,
                Row::Options,
                Row::Replay,
                Row::Quit
            ]
        );
        assert_eq!(
            rows(&Gate {
                world_map: true,
                ..career
            }),
            Row::ALL
        );
        // A Quick Race (session 2): no World Map nor Explore.
        assert_eq!(
            rows(&Gate {
                session: 2,
                world_map: true,
                ..career
            }),
            [
                Row::Resume,
                Row::Restart,
                Row::Options,
                Row::Replay,
                Row::Quit
            ]
        );
        // An outrun: no Restart nor Explore.
        assert_eq!(
            rows(&Gate {
                outrun: true,
                ..career
            }),
            [Row::Resume, Row::Options, Row::Replay, Row::Quit]
        );
        // Session 4 has no Replay.
        assert!(!rows(&Gate {
            session: NO_REPLAY_SESSION,
            ..career
        })
        .contains(&Row::Replay));
        // Online (a LAN race, a Quick Race's session): no Restart nor
        // Replay.
        assert_eq!(
            rows(&Gate {
                session: 2,
                online: true,
                ..career
            }),
            [Row::Resume, Row::Options, Row::Quit]
        );
    }

    /// `0x4C2640`'s three conditions (`0x4C26B0`'s too): the recorder, an
    /// instant held, the streamer idle.
    #[test]
    fn the_replay_row_is_live_with_an_instant_held() {
        assert!(replay_live(true, 1, false));
        assert!(replay_live(true, 2, false));
        assert!(!replay_live(false, 2, false));
        assert!(!replay_live(true, 0, false));
        assert!(!replay_live(true, 2, true));
    }

    /// The dialog opens on Cancel; LEFT to OK, RIGHT back, no wrap; Accept
    /// answers the focused one, BACK Cancel.
    #[test]
    fn the_question_opens_on_cancel() {
        use crate::fe_screen_sounds::Press;
        let mut q = Question::open(Ask::Restart);
        assert!(!q.ok);
        assert_eq!(q.press(Press::Right), Answer::Open);
        assert!(!q.ok);
        assert_eq!(q.press(Press::Accept), Answer::No);
        let mut q = Question::open(Ask::Quit);
        assert_eq!(q.press(Press::Left), Answer::Open);
        assert_eq!(q.press(Press::Left), Answer::Open);
        assert!(q.ok);
        assert_eq!(q.press(Press::Accept), Answer::Yes(Ask::Quit));
        let mut q = Question::open(Ask::Explore);
        q.press(Press::Left);
        assert_eq!(q.press(Press::Back), Answer::No);
    }

    /// The screen holds the row: `OPTION_MASTER`, `ICON_TITLE` and ten
    /// slots; the dialog its body and two buttons; and InGameCommon's pack
    /// every row's icon.
    #[test]
    fn the_package_and_the_icons_are_there() {
        use crate::feng::rest_check::{bundle, package};
        let Some(pause) = package("GLOBAL/InGameCommon.bun", PACKAGE) else {
            return;
        };
        for name in ["OPTION_MASTER", "ICON_TITLE", "HEADER_TEXT"] {
            assert!(!pause.named(name).is_empty(), "{name}");
        }
        let slots = (1..=64)
            .take_while(|n| !pause.named(&format!("option_{n}")).is_empty())
            .count();
        assert!(slots >= Row::ALL.len(), "{slots}");
        let dialog = package("GLOBAL/InGameCommon.bun", DIALOG).unwrap();
        for hash in [
            crate::photo_shoot::question::BODY,
            crate::photo_shoot::question::YES,
            crate::photo_shoot::question::NO,
        ] {
            assert!(
                dialog.objects.iter().any(|object| object.hash == hash),
                "{hash:08X}"
            );
        }
        let common = bundle("GLOBAL/InGameCommon.bun").unwrap();
        let packs = crate::feng::texture_packs(&common);
        let index = crate::feng::PackIndex::new(&packs);
        for row in Row::ALL {
            let texture = index.texture(&packs, row.icon());
            assert!(texture.is_some(), "{row:?}");
            let texture = texture.unwrap();
            assert_eq!((texture.width, texture.height), (128, 64), "{row:?}");
        }
    }

    /// A row's English, as the language file says it.
    fn english_row(row: Row) -> &'static str {
        match row {
            Row::WorldMap => "Return to World Map",
            Row::Resume => "Resume Race",
            Row::Restart => "Restart",
            Row::Explore => "Return to Explore Mode",
            Row::Options => "Options",
            Row::Replay => "Replay",
            Row::Quit => "Quit to Main Menu",
        }
    }

    /// A question's English, as the language file says it.
    fn english_ask(ask: Ask, racing: bool) -> &'static str {
        match (ask, racing) {
            (Ask::WorldMap, true) => {
                "Back to the World Map?^All unsaved race progress will be lost."
            }
            (Ask::WorldMap, false) => "Back to the World Map?",
            (Ask::Restart, true) => "Restart race?^All unsaved race progress will be lost.",
            (Ask::Restart, false) => "Restart Race?",
            (Ask::Explore, true) => {
                "Return to Explore Mode?^All unsaved race progress will be lost."
            }
            (Ask::Explore, false) => "Return to Explore Mode?",
            (Ask::Quit, true) => "Quit to Main Menu?^All unsaved race progress will be lost.",
            (Ask::Quit, false) => "Quit to Main Menu?",
        }
    }

    /// The labels and bodies as English.bin reads them.
    #[test]
    fn the_words_are_the_language_files() {
        let Ok(english) = std::fs::read("../nfsu2/LANGUAGES/English.bin") else {
            return;
        };
        let strings = Strings::parse(&english);
        for row in Row::ALL {
            assert_eq!(strings.get(row.label()), Some(english_row(row)), "{row:?}");
        }
        for ask in [Ask::WorldMap, Ask::Restart, Ask::Explore, Ask::Quit] {
            for racing in [true, false] {
                assert_eq!(
                    strings.get(ask.body(racing, CAREER_SESSION)),
                    Some(english_ask(ask, racing)),
                    "{ask:?} {racing}"
                );
            }
        }
        assert_eq!(
            strings.get(Ask::Quit.body(false, 2)),
            Some("Quit to Main Menu?")
        );
        assert_eq!(strings.get(OK_TEXT), Some("OK"));
        assert_eq!(strings.get(CANCEL_TEXT), Some("Cancel"));
        // The header `0x4D9300` sets.
        assert_eq!(strings.get(0x6C83_9FBE), Some("Pause"));
    }
}
