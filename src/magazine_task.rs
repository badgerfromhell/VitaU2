//! The magazine shoots' timed task (`tools/research-rewards/
//! MAGAZINE_SHOOTS.md`): objective types 1 and 3, which a stage's win count
//! offers and only the task's start opens.
//!
//! **The original's**:
//! - **The offer** (`0x533B40`, built with group 16): a generic row of kind
//!   0 for the stage whose count `+7` equals the stage's wins sends its SMS
//!   and schedules its objective. Twenty rows do, one per magazine, their
//!   reward kind `+0x14` 4.
//! - **The meeting zone** (`0x527800`, `0x512A10`, `0x5135A0`): the row's
//!   own zone is live while its count stands and the row is not complete
//!   ((I) `0x527970`). There `UI_EngageEventDialog` shows the row's text
//!   (`0x515160`, `0x515250`): by its reward kind a body
//!   `ENGAGE_SHOWCASE_GENERIC_%d_BODY` (1 to 5, `0x43C1C0`'s draw) with the
//!   row's time (`0x577240`, flags 0) and the subject
//!   `WORLD_CHALLENGE_SUBJECT_REWARD_MAGAZINE`, Accept and Cancel, opening on
//!   Cancel (`0x498F00`).
//! - **Accept** (`0x541120` through `0x533BE0`, `objective_task::start`): the
//!   task runs on the row's seconds and the objective's progress `+4` is 2,
//!   the only thing that opens a magazine (`0x501150`).
//! - **The timer** (`0x5016A0`) under the pause gates; at 0 the task expires
//!   (`0x501600`) and flow 17 opens `UI_EngageShopDialog` (`0x498D00`) with
//!   "You did not get to the target zone on time. Do you wish to retry?"
//!   (`WORLD_CHALLENGE_FAIL`, the accept `0x039DF715`), opening on Cancel:
//!   Accept retries from the meeting zone with the start's heading
//!   (`0x5150D0`, the teardown's restart), Cancel or Back cancels
//!   (`0x501640`).
//! - **The photographer**: the objective's zone while its task runs, or once
//!   opened and not done (`0x532A50`, `0x501150`); type 1 through the
//!   camera, type 3 the cover at once, as the DVDs (`career_shoots`).
//! - **The drive** (`0x533BE0` on): `0x4DB820` only takes the meeting
//!   zone's notice down (`0x4DAB80` on notice type `0x12`); it registers no
//!   target. What shows the way is the key rebuild (`0x533310`): while a
//!   task is held only its target is keyed (`career::task_keys`), so the
//!   minimap's star, the World Map's "Special Event" and the world's
//!   `XEE_SHOWCASE` marker stand at the photographer and nothing else does.
//!   The HUD's countdown is its feature `+0x64` ([`countdown`],
//!   [`Countdown`]), shown while the task runs (`0x600090`'s high bit 4),
//!   the bank hidden meanwhile ([`bank_shown`]).
//! - **The arrival** ([`arrive`]): the photographer's zone is the 8 m
//!   square of `PathsFreeRoam.bin`, tested on the car's x and y every frame
//!   (`0x5EB040`, `0x5D9BF0`), at any speed. Entering it (`0x5EAFB0`,
//!   `0x532B10`) stops the timer (the task's state 3, `0x5016A0` ticks
//!   only state 1) and, the first time, opens its dialog by itself
//!   (`0x5011C0`: the progress row's flag bit 0, flow 17). The GPS's own
//!   arrival is not it.

use crate::career_race::KeyZone;
use crate::objective_task::{state, Progress, ResourceContext, Task};
use crate::sms_data::{GenericRow, MessageData};

/// `+0x14`: the magazine's reward kind (`0x515160`'s case 4).
pub const REWARD_SHOWCASE: u8 = 4;
/// `0x79B098`, and its five variants (`0x5151BE`).
pub const BODY_FORMAT: &str = "ENGAGE_SHOWCASE_GENERIC_%d_BODY";
pub const BODY_VARIANTS: u32 = 5;
/// `0x5152E4`: `WORLD_CHALLENGE_SUBJECT_REWARD_MAGAZINE`.
pub const SUBJECT: u32 = 0xE5B2_C887;
/// `0x515212`: the text when a key has none.
pub const FALLBACK: u32 = 0xC01A_6F63;
/// The failure (`0x4998E0`): `WORLD_CHALLENGE_FAIL` and the retry's label.
pub const FAIL_BODY: u32 = 0xC4DF_3B44;
pub const RETRY_LABEL: u32 = 0x039D_F715;
/// The failure's package (`0x78F910`), InGameCommon's.
pub const FAIL_PACKAGE: &str = "UI_EngageShopDialog.fng";

/// The magazine row whose meeting zone holds `point`: kind 0, a shoot's
/// reward, on `stage` with its count reached, its objective a magazine (type
/// 1 or 3) not done, and no task running. A magazine opened by a task lost
/// to a relaunch is offered again: `0x527970` lists the place until its
/// row's `+6` is 1, whatever the magazine's own state.
pub fn meeting<Z: KeyZone>(
    data: &MessageData,
    stage: i32,
    wins: u32,
    done: &dyn Fn(u32) -> bool,
    zones: &[Z],
    point: [f32; 2],
) -> Option<usize> {
    data.generic
        .iter()
        .find(|row| {
            offered(data, row, stage, wins, done)
                && zones
                    .iter()
                    .any(|zone| zone.name_hash() == row.zone_hash && zone.holds(point))
        })
        .map(|row| row.index)
}

/// A row's offer stands: its stage, its count reached, its magazine not
/// done ((I) `0x527970`).
pub fn offered(
    data: &MessageData,
    row: &GenericRow,
    stage: i32,
    wins: u32,
    done: &dyn Fn(u32) -> bool,
) -> bool {
    row.kind == 0
        && row.kind14 == REWARD_SHOWCASE
        && i32::from(row.stage) == stage
        && row.threshold >= 0
        && row.threshold as u32 <= wins
        && magazine(data, row).is_some_and(|hash| !done(hash))
}

/// The rows a finished magazine leaves to be marked done: `0x541960` sets
/// the task's row's own entry `+6` (its name's hash, `0x43DB50`,
/// `0x512F10`) as the task ends, and `0x527970` lists the row as a special
/// place until it is, so a row whose magazine is done and whose entry is
/// not still keyed its marker (run 0290's mark 3). A save from before the
/// port marked the row has the magazine alone. A row whose task started
/// (`started`, `+6` 2, `0x533BE0`) and was lost to a relaunch is the
/// original's state, not an older save's: it stays at 2.
pub fn rows_to_mark(
    data: &MessageData,
    done: &dyn Fn(u32) -> bool,
    started: &dyn Fn(u32) -> bool,
) -> Vec<u32> {
    data.generic
        .iter()
        .filter(|row| {
            !done(row.hash)
                && !started(row.hash)
                && magazine(data, row).is_some_and(|hash| done(hash))
        })
        .map(|row| row.hash)
        .collect()
}

/// The row's objective when it is a magazine (type 1 or 3): its hash.
pub fn magazine(data: &MessageData, row: &GenericRow) -> Option<u32> {
    let at = data.resource_by_event(row.resource_hash)?;
    let resource = &data.resources[at];
    matches!(resource.kind, 1 | 3).then_some(resource.event_hash)
}

/// `0x515160`'s body key: `ENGAGE_SHOWCASE_GENERIC_<draw + 1>_BODY`, `draw`
/// under [`BODY_VARIANTS`].
pub fn body_key(draw: u32) -> String {
    BODY_FORMAT.replacen("%d", &(draw % BODY_VARIANTS + 1).to_string(), 1)
}

/// The offer's body and subject (`0x515160`, `0x515250`): each key as
/// `0x4FF9D0` reads it, the default string where a file lacks it
/// (`0x515212`, `0x5152F2`), through `0x50C960`: the body's `%s` the row's
/// time (`0x577240`, flags 0, of `seconds * 4000 + 0.5`, `0x5151D6`), the
/// subject in `"%s"`.
pub fn offer_text(seconds: i32, draw: u32, strings: &crate::language::Strings) -> (String, String) {
    use crate::sms_data::format_one;
    let key = crate::feng::feng_hash(&body_key(draw));
    let time = crate::race_hud::time_text((f64::from(seconds) * 4000.0 + 0.5) as i64, 0);
    (
        format_one(strings.resolve(key), &time),
        format_one("%s", strings.resolve(SUBJECT)),
    )
}

/// The HUD's task countdown, `HUD_SingleRace.fng`'s feature `+0x64`
/// (`0x4F86D0`, high mask 4): `Show_case_backing`, `CurrentLapTimeText_2`
/// ("Time:") and `CurrentLapTime_2` (the one it writes, `+0x20`), under the
/// group at the top right where the bank stands.
pub mod countdown {
    /// `Show_case_backing` (`0x7984D8`).
    pub const BACKING: u32 = 0x9A4E_84A9;
    /// `CurrentLapTimeText_2` (`0x798CE0`).
    pub const LABEL: u32 = 0x6BF4_0D64;
    /// `CurrentLapTime_2` (`0x798CCC`).
    pub const TIME: u32 = 0xCD3A_501F;
    /// Their parent group.
    pub const GROUP: u32 = 0x30D5_9B88;
    /// The three the feature shows and hides.
    pub const OBJECTS: [u32; 3] = [BACKING, LABEL, TIME];
    /// `Animate` (`0x790EB0`) and `Animate_RED` (`0x795B34`) on the time,
    /// each one loop of its length.
    pub const ANIMATE: u32 = 0x5A8E_4EBE;
    pub const ANIMATE_RED: u32 = 0x82A8_FBB8;
    pub const ANIMATE_MS: f32 = 800.0;
    pub const ANIMATE_RED_MS: f32 = 500.0;
    /// `0x784560`: under this many seconds the time runs red.
    pub const RED_BELOW: f32 = 10.0;
    /// `0x786E70`: the text is the time as it is.
    pub const FORMAT: &str = "%s";
    /// `0x577240`'s flags: the zero-filled templates.
    pub const TIME_FLAGS: u32 = 4;
}

/// `0x600090`'s free-roam high bit 4: a task held (`0x501690`, the row)
/// and running (`0x501680`, state 1). Expired, at its target or retrying,
/// the countdown is down.
pub fn countdown_shown(task: &Task) -> bool {
    task.row.is_some() && task.state == state::RUNNING
}

/// `0x4A9EF0`: the bank shows only while no task runs (`0x501680`); the
/// countdown takes its place.
pub fn bank_shown(task: &Task) -> bool {
    task.state != state::RUNNING
}

/// The countdown's own memory: the script running on the time and the
/// second it started (`0x51D040` asks whether it already runs).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Countdown {
    running: Option<(u32, f32)>,
    text: String,
}

/// What the countdown draws.
#[derive(Clone, Debug, PartialEq)]
pub struct CountdownView {
    pub text: String,
    /// The time's script and its time within the loop, ms.
    pub script: u32,
    pub ms: f32,
}

impl Countdown {
    /// One HUD update (`0x4C9210`) at `now` seconds. While the feature
    /// shows ([`countdown_shown`]) and the timer is above 0 (`0x7D7D3C`),
    /// the time is `0x577240` with flags 4 of `trunc(t * 4000 + 0.5)`, and
    /// `Animate` at 10 s or more or `Animate_RED` under is started from 0
    /// unless it already runs (`0x51CF70(.., 1)`). At 0 the text is left as
    /// it was. Hidden, the script runs on.
    pub fn update(&mut self, task: &Task, now: f32) -> Option<CountdownView> {
        if !countdown_shown(task) {
            return None;
        }
        if task.timer > 0.0 {
            let ticks = (f64::from(task.timer) * 4000.0 + 0.5) as i64;
            self.text = countdown::FORMAT.replacen(
                "%s",
                &crate::race_hud::time_text(ticks, countdown::TIME_FLAGS),
                1,
            );
            let wanted = if task.timer >= countdown::RED_BELOW {
                countdown::ANIMATE
            } else {
                countdown::ANIMATE_RED
            };
            if self.running.is_none_or(|(script, _)| script != wanted) {
                self.running = Some((wanted, now));
            }
        }
        let (script, start) = self.running?;
        let length = if script == countdown::ANIMATE {
            countdown::ANIMATE_MS
        } else {
            countdown::ANIMATE_RED_MS
        };
        Some(CountdownView {
            text: self.text.clone(),
            script,
            ms: ((now - start) * 1000.0).max(0.0).rem_euclid(length),
        })
    }

    /// The feature's changes on `HUD_SingleRace.fng`: its three objects
    /// shown, the time's text and script.
    pub fn changes(view: &CountdownView) -> crate::feng::Changes {
        let mut changes = crate::feng::Changes::default();
        changes.only = Some(countdown::OBJECTS.into_iter().collect());
        for hash in countdown::OBJECTS {
            changes.by_hash.entry(hash).or_default().hidden = Some(false);
        }
        let time = changes.by_hash.entry(countdown::TIME).or_default();
        time.text = Some(view.text.clone());
        time.script = Some((view.script, view.ms));
        changes
    }
}

/// What entering a photographer's zone did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Arrival {
    /// The first arrival: the dialog opens by itself (`0x5011C0`'s flow
    /// 17, `0x498D00` on the engaged zone).
    pub dialog: bool,
    /// The zone is the task's target: its state 3, the timer stopped.
    pub stopped: bool,
}

/// `0x532B10`'s objective branch on entering `resource`'s zone: the
/// resource arrives (`0x5011C0`, [`crate::objective_task::resource_arrive`]:
/// the first arrival of one with a progress row whose flag bit 0 is clear,
/// with no flow pending (`latch`, `0x861E78`), sets the bit and opens the
/// dialog); then, a task held whose row's resource (`+0xC`) is this one
/// (`+0x20`), its state is 3 (`career + 0xD1C`).
pub fn arrive(
    task: &mut Task,
    row: Option<&GenericRow>,
    resource: &crate::sms_data::Resource,
    context: &mut ResourceContext,
    progress: &mut [Progress],
    latch: bool,
) -> Arrival {
    let dialog = crate::objective_task::resource_arrive(context, resource, progress, latch);
    let stopped =
        task.row.is_some() && row.is_some_and(|row| row.resource_hash == resource.event_hash);
    if stopped {
        task.state = state::AT_RESOURCE;
    }
    Arrival { dialog, stopped }
}

/// The engage dialogs, all opening on Cancel (`0x498F00`, `0x499690`, the
/// shown event's highlight of `+0x50`): LEFT is Accept, RIGHT Cancel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    /// The meeting zone's offer, the generic row's index.
    Offer(usize),
    /// The expired task's retry.
    Failed(usize),
    /// A shop's door (`UI_EngageShopDialog`, `0x4B5300`), the door's index.
    Shop(usize),
}

/// A question and its focus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Question {
    pub ask: Ask,
    pub accept: bool,
}

/// A button on a question.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Accept,
    Back,
    Left,
    Right,
}

/// What a press decides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// The offer taken (`0x541120`).
    Start(usize),
    /// The offer left (`0x4031C0`, nothing for a generic row).
    Leave,
    /// The failed task retried (`0x5150D0`).
    Retry(usize),
    /// The failed task cancelled (`0x501640`).
    Cancel(usize),
    /// The shop entered (`0x499640`, `0x499470`), the door's index.
    Enter(usize),
}

impl Question {
    pub fn new(ask: Ask) -> Question {
        Question { ask, accept: false }
    }

    /// One press; the answer when it closes the question.
    pub fn press(&mut self, press: Press) -> Option<Answer> {
        match (press, self.ask) {
            (Press::Left, _) => self.accept = true,
            (Press::Right, _) => self.accept = false,
            (Press::Accept, Ask::Offer(row)) => {
                return Some(if self.accept {
                    Answer::Start(row)
                } else {
                    Answer::Leave
                })
            }
            (Press::Back, Ask::Offer(_)) => return Some(Answer::Leave),
            (Press::Accept, Ask::Failed(row)) if self.accept => return Some(Answer::Retry(row)),
            (Press::Accept | Press::Back, Ask::Failed(row)) => return Some(Answer::Cancel(row)),
            // Cancel (`0x4031C0`) and Back alike leave; the port keeps no
            // zone state for the first.
            (Press::Accept, Ask::Shop(door)) if self.accept => return Some(Answer::Enter(door)),
            (Press::Accept | Press::Back, Ask::Shop(_)) => return Some(Answer::Leave),
        }
        None
    }
}

/// The focused button's script and the other's, after the dialog's fade.
fn focus(changes: &mut crate::feng::Changes, accept: bool, ms: f32) {
    use crate::objective_dialogue::{ACCEPT, CANCEL};
    use crate::photo_shoot::script::{DIALOG_FADE_MS, FADE_IN, HIGHLIGHT, UNHIGHLIGHT};
    for (hash, focused) in [(ACCEPT, accept), (CANCEL, !accept)] {
        let change = changes.by_hash.entry(hash).or_default();
        change.hidden = Some(false);
        change.script = Some(if ms < DIALOG_FADE_MS {
            (FADE_IN, ms)
        } else if focused {
            (HIGHLIGHT, 0.0)
        } else {
            (UNHIGHLIGHT, 0.0)
        });
    }
}

/// `UI_EngageEventDialog` for a generic row (`0x4991B0`): the row's body and
/// subject, the sender line, Accept and Cancel shown, Button3 hidden.
pub fn offer_changes(text: &[String; 3], accept: bool, ms: f32) -> crate::feng::Changes {
    use crate::photo_shoot::engage;
    let mut changes = crate::feng::Changes::default();
    for (hash, text) in [
        (engage::BODY, &text[0]),
        (engage::SUBJECT, &text[1]),
        (engage::SENDER, &text[2]),
    ] {
        changes.by_hash.entry(hash).or_default().text = Some(text.clone());
    }
    for hash in [engage::THIRD, engage::THIRD_FRAME] {
        changes.by_hash.entry(hash).or_default().hidden = Some(true);
    }
    for hash in [engage::ACCEPT_FRAME, engage::CANCEL_FRAME] {
        changes.by_hash.entry(hash).or_default().hidden = Some(false);
    }
    focus(&mut changes, accept, ms);
    changes
}

/// `UI_EngageShopDialog` for the failed task (`0x4998E0`'s task branch):
/// the failure on the body and the retry on Accept as their labels
/// (`0x50C900` sets each object's label hash, `0x499934`, `0x499953`), so
/// a file lacking one leaves the package's own text, as the original's
/// labels do; the subject the empty string (`0x783FE5`, `0x499966`).
pub fn fail_changes(
    accept: bool,
    ms: f32,
    strings: &crate::language::Strings,
) -> crate::feng::Changes {
    use crate::objective_dialogue::{ACCEPT, SHOP_BODY, SHOP_SUBJECT};
    let mut changes = crate::feng::Changes::default();
    if let Some(body) = strings.get(FAIL_BODY) {
        changes.by_hash.entry(SHOP_BODY).or_default().text = Some(body.to_string());
    }
    changes.by_hash.entry(SHOP_SUBJECT).or_default().text = Some(String::new());
    focus(&mut changes, accept, ms);
    if let Some(retry) = strings.get(RETRY_LABEL) {
        changes.by_hash.entry(ACCEPT).or_default().text = Some(retry.to_string());
    }
    changes
}

/// The shop dialog's three texts (`0x4998E0`, `objective_dialogue::
/// shop_display`): the body, the subject and the Accept label, each empty
/// where nothing is written. The unique task's body (`0x515330`) is
/// `ENTER_UNIQUE_SHOP_MESSAGE_BODY`, or the fallback where the language has
/// none.
pub fn shop_text(
    display: &crate::objective_dialogue::ShopDisplay,
    strings: &crate::language::Strings,
) -> [String; 3] {
    use crate::objective_dialogue::{ACCEPT, SHOP_BODY, SHOP_SUBJECT};
    let mut text: [String; 3] = Default::default();
    for write in &display.writes {
        let value = match (write.literal, write.key) {
            (Some(literal), _) => literal.to_string(),
            (None, Some(key)) => strings
                .get(key)
                .or_else(|| write.formatter.and_then(|_| strings.get(FALLBACK)))
                .unwrap_or("")
                .to_string(),
            (None, None) => String::new(),
        };
        let at = match write.object {
            SHOP_BODY => 0,
            SHOP_SUBJECT => 1,
            ACCEPT => 2,
            _ => continue,
        };
        text[at] = value;
    }
    text
}

/// `UI_EngageShopDialog` for a shop's door: its texts, the Accept label
/// left to the package where none is written.
pub fn shop_changes(text: &[String; 3], accept: bool, ms: f32) -> crate::feng::Changes {
    use crate::objective_dialogue::{ACCEPT, SHOP_BODY, SHOP_SUBJECT};
    let mut changes = crate::feng::Changes::default();
    changes.by_hash.entry(SHOP_BODY).or_default().text = Some(text[0].clone());
    changes.by_hash.entry(SHOP_SUBJECT).or_default().text = Some(text[1].clone());
    focus(&mut changes, accept, ms);
    if !text[2].is_empty() {
        changes.by_hash.entry(ACCEPT).or_default().text = Some(text[2].clone());
    }
    changes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sms_data::Resource;

    const GLOBALB: &str = "../nfsu2/GLOBAL/GLOBALB.BUN";

    fn data() -> Option<MessageData> {
        let bytes = std::fs::read(GLOBALB).ok()?;
        crate::sms_data::MessageData::parse(&bytes)
    }

    /// Twenty rows offer a magazine, one each, all kind 0 and reward kind
    /// 4, by stage, count and seconds; no row names a DVD.
    #[test]
    fn twenty_rows_offer_the_magazines() {
        let Some(data) = data() else {
            return;
        };
        let mut offers: Vec<(i16, i8, i32)> = Vec::new();
        let mut seen = Vec::new();
        for row in &data.generic {
            let Some(at) = data.resource_by_event(row.resource_hash) else {
                continue;
            };
            let resource: &Resource = &data.resources[at];
            assert!(matches!(resource.kind, 1 | 3), "{} names a DVD", row.name);
            assert_eq!((row.kind, row.kind14), (0, REWARD_SHOWCASE), "{}", row.name);
            assert!(!seen.contains(&resource.event_hash));
            seen.push(resource.event_hash);
            offers.push((row.stage, row.threshold, row.seconds));
        }
        assert_eq!(
            offers,
            [
                (2, 4, 120),
                (2, 8, 120),
                (3, 2, 170),
                (3, 6, 105),
                (3, 11, 110),
                (3, 18, 120),
                (4, 3, 120),
                (4, 7, 155),
                (4, 11, 150),
                (4, 16, 110),
                (4, 20, 80),
                (4, 27, 200),
                (5, 4, 105),
                (5, 9, 170),
                (5, 16, 90),
                (5, 20, 75),
                (5, 25, 75),
                (5, 28, 45),
                (5, 32, 75),
                (5, 34, 105),
            ]
        );
        // The offer stands from its count, at its stage, until done.
        let row = data
            .generic
            .iter()
            .find(|row| row.stage == 2 && row.threshold == 4)
            .unwrap();
        let hash = magazine(&data, row).unwrap();
        assert!(!offered(&data, row, 2, 3, &|_| false));
        assert!(offered(&data, row, 2, 4, &|_| false));
        assert!(offered(&data, row, 2, 9, &|_| false));
        assert!(!offered(&data, row, 3, 9, &|_| false));
        assert!(!offered(&data, row, 2, 9, &|h| h == hash));
    }

    /// A done magazine leaves its row to be marked (`0x541960`); a row
    /// marked already, or whose magazine is open, is left alone.
    #[test]
    fn a_done_magazine_marks_its_row() {
        let Some(data) = data() else {
            return;
        };
        let row = data
            .generic
            .iter()
            .find(|row| row.name == "STAGE_5_SHOW_6")
            .expect("STAGE_5_SHOW_6");
        let hash = magazine(&data, row).unwrap();
        let never = |_: u32| false;
        assert!(rows_to_mark(&data, &never, &never).is_empty());
        assert_eq!(rows_to_mark(&data, &|h| h == hash, &never), [row.hash]);
        assert!(rows_to_mark(&data, &|h| h == hash || h == row.hash, &never).is_empty());
        // Its task started and lost: the row stays at `+6` 2.
        assert!(rows_to_mark(&data, &|h| h == hash, &|h| h == row.hash).is_empty());
    }

    /// The failure dialog leaves the package's own text where a file lacks
    /// a label, and draws the file's where it has it.
    #[test]
    fn the_failure_writes_its_labels() {
        use crate::objective_dialogue::{ACCEPT, SHOP_BODY, SHOP_SUBJECT};
        let empty = crate::language::Strings::default();
        let changes = fail_changes(true, 500.0, &empty);
        let text =
            |c: &crate::feng::Changes, hash: u32| c.by_hash.get(&hash).and_then(|c| c.text.clone());
        assert_eq!(text(&changes, SHOP_BODY), None);
        assert_eq!(text(&changes, ACCEPT), None);
        assert_eq!(text(&changes, SHOP_SUBJECT), Some(String::new()));
        let Ok(english) = std::fs::read("../nfsu2/LANGUAGES/English.bin") else {
            return;
        };
        let strings = crate::language::Strings::parse(&english);
        let changes = fail_changes(true, 500.0, &strings);
        assert_eq!(text(&changes, ACCEPT).as_deref(), strings.get(RETRY_LABEL));
        assert!(text(&changes, SHOP_BODY)
            .unwrap()
            .contains("did not get to the target zone"));
    }

    /// The body's key by the draw and the time in it.
    #[test]
    fn the_offer_reads_its_time() {
        assert_eq!(body_key(0), "ENGAGE_SHOWCASE_GENERIC_1_BODY");
        assert_eq!(body_key(9), "ENGAGE_SHOWCASE_GENERIC_5_BODY");
        let Ok(english) = std::fs::read("../nfsu2/LANGUAGES/English.bin") else {
            return;
        };
        let strings = crate::language::Strings::parse(&english);
        let (body, subject) = offer_text(120, 0, &strings);
        assert!(body.contains("2:00.00 to get to his location"), "{body}");
        assert_eq!(subject, "Subject: Magazine Cover Opportunity");
        assert!(strings
            .get(FAIL_BODY)
            .unwrap()
            .contains("did not get to the target zone"));
    }

    /// Both questions open on Cancel; LEFT then Accept takes them.
    #[test]
    fn the_questions_open_on_cancel() {
        let mut offer = Question::new(Ask::Offer(3));
        assert_eq!(offer.press(Press::Accept), Some(Answer::Leave));
        offer.press(Press::Left);
        assert_eq!(offer.press(Press::Accept), Some(Answer::Start(3)));
        assert_eq!(
            Question::new(Ask::Offer(3)).press(Press::Back),
            Some(Answer::Leave)
        );
        let mut failed = Question::new(Ask::Failed(3));
        assert_eq!(failed.press(Press::Accept), Some(Answer::Cancel(3)));
        failed.press(Press::Left);
        assert_eq!(failed.press(Press::Accept), Some(Answer::Retry(3)));
        failed.press(Press::Right);
        assert_eq!(failed.press(Press::Back), Some(Answer::Cancel(3)));
    }

    /// The shop's door opens on Cancel too; Accept on Accept enters.
    #[test]
    fn the_door_opens_on_cancel() {
        let mut door = Question::new(Ask::Shop(7));
        assert_eq!(door.press(Press::Accept), Some(Answer::Leave));
        door.press(Press::Left);
        assert_eq!(door.press(Press::Accept), Some(Answer::Enter(7)));
        assert_eq!(
            Question::new(Ask::Shop(7)).press(Press::Back),
            Some(Answer::Leave)
        );
    }

    /// The door's texts: a Body shop's own body, its subject and Accept;
    /// with a task held, the unique body under the same subject and the
    /// package's Accept; a failed task's retry under no subject.
    #[test]
    fn the_door_says_the_unique_body_while_a_task_runs() {
        use crate::objective_dialogue::{shop_display, ShopView};
        use crate::objective_task::Task;
        let Ok(english) = std::fs::read("../nfsu2/LANGUAGES/English.bin") else {
            return;
        };
        let strings = crate::language::Strings::parse(&english);
        let has = |key: u32| strings.get(key).is_some();
        let shop = ShopView {
            name: "CC_BODYSHOP_1",
            hash: crate::career::bstring_hash("CC_BODYSHOP_1"),
            kind: 2,
        };
        let idle = shop_text(
            &shop_display(&Task::default(), Some(&shop), &[], &has),
            &strings,
        );
        assert!(idle.iter().all(|t| !t.is_empty()), "{idle:?}");
        let held = Task {
            row: Some(0),
            ..Task::default()
        };
        let unique = shop_text(&shop_display(&held, Some(&shop), &[], &has), &strings);
        assert_eq!(unique[0], strings.get(0xE514_579D).unwrap());
        assert_eq!(
            (unique[1].as_str(), unique[2].as_str()),
            (idle[1].as_str(), "")
        );
        let failed = Task {
            row: Some(0),
            failed: 1,
            ..Task::default()
        };
        let retry = shop_text(&shop_display(&failed, Some(&shop), &[], &has), &strings);
        assert_eq!(retry[0], strings.get(FAIL_BODY).unwrap());
        assert_eq!(retry[1], "");
        assert_eq!(retry[2], strings.get(RETRY_LABEL).unwrap());
    }

    /// The countdown shows while the task runs and only then, the bank
    /// meanwhile hidden; its time is `0x577240`'s flags 4 of the rounded
    /// ticks, `Animate` started once from 10 s up and `Animate_RED` under,
    /// each looping.
    #[test]
    fn the_countdown_runs_with_the_task() {
        let mut task = Task {
            timer: 45.0,
            row: Some(17),
            state: state::RUNNING,
            ..Task::default()
        };
        assert!(countdown_shown(&task) && !bank_shown(&task));
        let mut hud = Countdown::default();
        let first = hud.update(&task, 100.0).unwrap();
        assert_eq!(first.text, "45.00");
        assert_eq!((first.script, first.ms), (countdown::ANIMATE, 0.0));
        task.timer = 44.5;
        let later = hud.update(&task, 100.5).unwrap();
        assert_eq!(later.text, crate::race_hud::time_text(178_000, 4));
        assert_eq!((later.script, later.ms), (countdown::ANIMATE, 500.0));
        // Not restarted while it runs: its loop goes on.
        task.timer = 30.0;
        assert_eq!(hud.update(&task, 101.0).unwrap().ms, 200.0);
        // 2:00 prints its minutes; a rounding half up (`+0.5`).
        task.timer = 120.0;
        assert_eq!(hud.update(&task, 101.0).unwrap().text, " 2:00.00");
        task.timer = 9.999_9;
        let red = hud.update(&task, 102.0).unwrap();
        assert_eq!((red.script, red.ms), (countdown::ANIMATE_RED, 0.0));
        assert_eq!(red.text, "10.00");
        task.timer = 9.0;
        assert_eq!(hud.update(&task, 102.75).unwrap().ms, 250.0);
        // At its target, expired or retrying the feature is down.
        for gone in [state::AT_RESOURCE, state::EXPIRED, state::RETRYING] {
            let held = Task {
                state: gone,
                ..task
            };
            assert!(hud.update(&held, 103.0).is_none());
            assert!(!countdown_shown(&held) && bank_shown(&held));
        }
        assert!(hud.update(&Task::default(), 103.0).is_none());
        assert!(bank_shown(&Task::default()));
        let changes = Countdown::changes(&red);
        assert_eq!(
            changes
                .by_hash
                .get(&countdown::TIME)
                .and_then(|c| c.text.clone()),
            Some("10.00".to_string())
        );
    }

    /// The feature's objects in the free-roam HUD: the three under their
    /// group, the time's two scripts the loops the module plays; with the
    /// changes all three draw, and nothing else does.
    #[test]
    fn the_countdown_is_the_huds_feature() {
        use crate::feng::rest_check::{fonts_and_strings, package, unexplained};
        let (Some((mut fonts, strings)), Some(package), Ok(english)) = (
            fonts_and_strings(),
            package("GLOBAL/InGameFreeRoam.bun", "HUD_SingleRace.fng"),
            std::fs::read("../nfsu2/LANGUAGES/English.bin"),
        ) else {
            return;
        };
        // The language file's fonts beside GLOBALA's, as the runtime holds
        // them (`load_front_end`): the time's is TT38bi.
        for (hash, font) in crate::feng::fonts(&english) {
            fonts.entry(hash).or_insert(font);
        }
        let group = package
            .objects
            .iter()
            .find(|o| o.hash == countdown::GROUP)
            .unwrap();
        for (hash, name) in [
            (countdown::BACKING, "Show_case_backing"),
            (countdown::LABEL, "CurrentLapTimeText_2"),
            (countdown::TIME, "CurrentLapTime_2"),
        ] {
            assert_eq!(crate::feng::feng_hash(name), hash);
            let object = package.objects.iter().find(|o| o.hash == hash).unwrap();
            assert_eq!(object.parent, Some(group.guid), "{name}");
        }
        let time = package
            .objects
            .iter()
            .find(|o| o.hash == countdown::TIME)
            .unwrap();
        for (script, length) in [
            (countdown::ANIMATE, countdown::ANIMATE_MS),
            (countdown::ANIMATE_RED, countdown::ANIMATE_RED_MS),
        ] {
            let script = time.script(script).unwrap();
            assert_eq!((script.length as f32, script.flags & 3), (length, 1));
        }
        // A blink: the time at alpha 0 at the loop's ends, whole from 300
        // to 540 ms (`Animate_RED` 160 to 340).
        let view = CountdownView {
            text: "45.00".to_string(),
            script: countdown::ANIMATE,
            ms: 400.0,
        };
        let changes = Countdown::changes(&view);
        let drawn = crate::feng::quads(&package, &changes, &fonts, &strings);
        for hash in countdown::OBJECTS {
            let at = package.objects.iter().position(|o| o.hash == hash).unwrap();
            assert!(
                drawn.iter().any(|q| q.object == at && q.colours[0][3] > 0),
                "{hash:08X}"
            );
        }
        assert!(drawn
            .iter()
            .all(|q| countdown::OBJECTS.contains(&package.objects[q.object].hash)));
        assert!(unexplained(&package, &changes, &fonts, &strings, &[]).is_empty());
    }

    /// Entering the photographer's zone of the running task stops its
    /// timer; the first arrival opens the dialog, a later one or one with a
    /// flow pending does not; another resource's zone stops nothing.
    #[test]
    fn the_arrival_stops_the_timer_and_opens_once() {
        use crate::objective_task::{start, tick, TickGates};
        let Some(data) = data() else {
            return;
        };
        let row = data.generic.iter().find(|row| row.seconds == 45).unwrap();
        let at = data.resource_by_event(row.resource_hash).unwrap();
        let resource = &data.resources[at];
        let mut task = Task::default();
        let mut progress = Vec::new();
        start(&mut task, row, &data, &mut progress, 0);
        let mut context = ResourceContext::default();
        let latched = arrive(
            &mut task,
            Some(row),
            resource,
            &mut context,
            &mut progress,
            true,
        );
        assert_eq!(
            latched,
            Arrival {
                dialog: false,
                stopped: true
            }
        );
        let mut task = Task::default();
        let mut progress = Vec::new();
        start(&mut task, row, &data, &mut progress, 0);
        let first = arrive(
            &mut task,
            Some(row),
            resource,
            &mut context,
            &mut progress,
            false,
        );
        assert_eq!(
            first,
            Arrival {
                dialog: true,
                stopped: true
            }
        );
        assert_eq!(task.state, state::AT_RESOURCE);
        assert!(!tick(&mut task, 100.0, &TickGates::default()).ticked);
        assert!(!countdown_shown(&task));
        let again = arrive(
            &mut task,
            Some(row),
            resource,
            &mut context,
            &mut progress,
            false,
        );
        assert!(!again.dialog && again.stopped);
        // Another magazine's zone while this task runs: not the target.
        let other = data
            .resources
            .iter()
            .find(|r| matches!(r.kind, 1 | 3) && r.event_hash != resource.event_hash)
            .unwrap();
        let mut running = Task::default();
        start(&mut running, row, &data, &mut Vec::new(), 0);
        let elsewhere = arrive(&mut running, Some(row), other, &mut context, &mut [], false);
        assert!(!elsewhere.stopped && !elsewhere.dialog);
        assert_eq!(running.state, state::RUNNING);
    }

    /// A magazine started with 45 s expires after 45 s of ticks, not
    /// before; a paused frame does not count.
    #[test]
    fn the_task_expires_on_its_seconds() {
        use crate::objective_task::{start, state, tick, Task, TickGates};
        let Some(data) = data() else {
            return;
        };
        let row = data.generic.iter().find(|row| row.seconds == 45).unwrap();
        let mut task = Task::default();
        let mut progress = Vec::new();
        start(&mut task, row, &data, &mut progress, 0);
        let hash = magazine(&data, row).unwrap();
        assert!(progress.iter().any(|p| p.hash == hash && p.state4 == 2));
        let paused = TickGates {
            pause_430560: true,
            ..TickGates::default()
        };
        assert!(!tick(&mut task, 100.0, &paused).ticked);
        for _ in 0..44 {
            assert!(tick(&mut task, 1.0, &TickGates::default())
                .expired
                .is_none());
        }
        assert_eq!(task.state, state::RUNNING);
        assert!(tick(&mut task, 1.0, &TickGates::default())
            .expired
            .is_some());
        assert_eq!((task.state, task.failed), (state::EXPIRED, 1));
    }
}
