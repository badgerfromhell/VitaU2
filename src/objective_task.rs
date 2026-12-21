//! A generic objective task and a resource's arrival (item 70, research note N14
//! step 8, `n14_task_lifecycle_spec.json`; `0x533BE0`, `0x5016A0`,
//! `0x501600`, `0x501640`, `0x5150D0`, `0x533CF0`, `0x514FD0`, `0x54CAF0`,
//! `0x5419C0`, `0x541960`, `0x561720`, `0x5011C0`, `0x514810`, `0x551320`).
//!
//! - **The task** (career `+0xC00`, global `85B940`): a failed byte `+0`, a
//!   timer `+4` (a float, the row's seconds), the row `+8`, the heading
//!   `+118` (16 bits) and the state `+11C`: 0 none, 1 running, 2 at its
//!   shop, 3 at its resource, 4 the reward screen, 5 completing, 6 expired,
//!   7 cancelled, 8 retrying. Its fields are not in the career's save; only
//!   the progress rows (8 bytes: the hash, `+4` the state, `+5` flags, `+6`
//!   the complete byte) and the objective manager are.
//! - **A start** (`0x541120` through `0x533BE0`): clears the failed byte,
//!   loads the timer and the heading, makes the row's progress entry
//!   complete byte 2 (in progress) and, if the row's resource is one, that
//!   resource's state byte 2; the key list is rebuilt twice for a resource,
//!   once without.
//! - **The tick** (`0x5016A0`, called by `0x551320` when no pause gate is on
//!   and the career state is 0 or 9): the retained subtraction is compared
//!   with zero before rounding; `<= 0` expires the task (failed, state 6,
//!   flow 17) unless it is already 6.
//! - **Completion** (`0x5419C0`): state 5, the row's complete byte 1 for
//!   good, state 0 and the row gone; the resource completion (`0x541960`)
//!   completes only from state 3.
//! - **Cancel** and **retry** (`0x501640`, `0x5150D0`) set state 7 or 8 and
//!   act on the teardown (`0x4993E0` through `0x533CF0`), which only runs
//!   for a task that failed.
//!
//! The resource (`career + 0x4210`, global `85EF50`) is a second record: an
//! active byte, the event hash, the duration, a timer byte and the
//! remaining seconds.

use crate::objective_queue::Manager;
use crate::sms_data::{GenericRow, MessageData, Resource};

/// The task's states.
pub mod state {
    pub const NONE: u32 = 0;
    pub const RUNNING: u32 = 1;
    pub const AT_SHOP: u32 = 2;
    pub const AT_RESOURCE: u32 = 3;
    pub const REWARD: u32 = 4;
    pub const COMPLETING: u32 = 5;
    pub const EXPIRED: u32 = 6;
    pub const CANCELLED: u32 = 7;
    pub const RETRYING: u32 = 8;
}

/// An 8-byte progress row (`career + 0x7B00`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    pub hash: u32,
    pub state4: u8,
    pub flags5: u8,
    pub complete6: u8,
}

/// The first progress row of a key, made if it is missing (`0x512F10`).
pub fn progress_get(list: &mut Vec<Progress>, key: u32) -> &mut Progress {
    let at = match list.iter().position(|p| p.hash == key) {
        Some(at) => at,
        None => {
            list.push(Progress {
                hash: key,
                state4: 0,
                flags5: 0,
                complete6: 0,
            });
            list.len() - 1
        }
    };
    &mut list[at]
}

/// The task.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Task {
    pub failed: u8,
    pub timer: f32,
    /// The row's index in `MessageData::generic`.
    pub row: Option<usize>,
    pub heading: u16,
    pub state: u32,
}

/// What a start did to the lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Started {
    /// The row's zone, registered with the row (`0x4DB820`).
    pub zone_hash: u32,
    pub row_offset: usize,
    pub list_rebuilds: u8,
}

/// `0x533BE0`.
pub fn start(
    task: &mut Task,
    row: &GenericRow,
    data: &MessageData,
    progress: &mut Vec<Progress>,
    heading: u32,
) -> Started {
    task.failed = 0;
    task.timer = row.seconds as f32;
    task.row = Some(row.index);
    task.heading = heading as u16;
    task.state = state::RUNNING;
    progress_get(progress, row.hash).complete6 = 2;
    let resource = data.resource_by_event(row.resource_hash);
    if let Some(r) = resource {
        progress_get(progress, data.resources[r].event_hash).state4 = 2;
    }
    Started {
        zone_hash: row.zone_hash,
        row_offset: row.file_offset,
        list_rebuilds: if resource.is_some() { 2 } else { 1 },
    }
}

/// The flow an expiry raises: latch `861E78` and flow 17 with `8900AC + 8`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Expired;

/// `0x501600`: a task already in state 6 is left alone.
pub fn expire(task: &mut Task) -> Option<Expired> {
    if task.state == state::EXPIRED {
        return None;
    }
    task.failed = 1;
    task.state = state::EXPIRED;
    Some(Expired)
}

/// The gates of `0x551320`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TickGates {
    pub pause_430560: bool,
    pub pause_430550: bool,
    /// `career + 0x713C`: 0 and 9 tick.
    pub career_state: u32,
}

impl TickGates {
    pub fn allows(&self) -> bool {
        !self.pause_430560 && !self.pause_430550 && matches!(self.career_state, 0 | 9)
    }
}

/// A tick's result.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ticked {
    pub ticked: bool,
    /// The retained subtraction, before it is stored as a float.
    pub retained: Option<f64>,
    pub expired: Option<Expired>,
}

/// `0x5016A0`.
pub fn tick(task: &mut Task, dt: f32, gates: &TickGates) -> Ticked {
    if !gates.allows() || task.row.is_none() || task.state != state::RUNNING {
        return Ticked {
            ticked: false,
            retained: None,
            expired: None,
        };
    }
    let wide = f64::from(task.timer) - f64::from(dt);
    task.timer = wide as f32;
    Ticked {
        ticked: true,
        retained: Some(wide),
        expired: if wide <= 0.0 { expire(task) } else { None },
    }
}

/// What a completion did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Completed {
    pub completed: bool,
    pub list_rebuilds: u8,
}

/// `0x5419C0` (`only_resource` is `0x541960`: from state 3 only).
pub fn complete(
    task: &mut Task,
    row: &GenericRow,
    progress: &mut Vec<Progress>,
    only_resource: bool,
) -> Completed {
    if only_resource && task.state != state::AT_RESOURCE {
        return Completed {
            completed: false,
            list_rebuilds: 0,
        };
    }
    task.state = state::COMPLETING;
    progress_get(progress, row.hash).complete6 = 1;
    task.state = state::NONE;
    task.row = None;
    Completed {
        completed: true,
        list_rebuilds: 1,
    }
}

/// `0x501640`: state 7, and the resource's progress back to 0. Returns
/// whether the resource had a progress row.
pub fn cancel(task: &mut Task, row: &GenericRow, progress: &mut [Progress]) -> bool {
    task.state = state::CANCELLED;
    match progress.iter_mut().find(|p| p.hash == row.resource_hash) {
        Some(p) => {
            p.state4 = 0;
            true
        }
        None => false,
    }
}

/// A retry's teleport (`0x5150D0`): the zone's position and the task's
/// heading, then flow 8 with 13.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Retry {
    pub teleport: Option<([f32; 3], u16)>,
    pub flow: Option<[u32; 2]>,
}

/// `0x5150D0`: state 8; a missing zone returns.
pub fn retry(task: &mut Task, zone: Option<[f32; 3]>) -> Retry {
    task.state = state::RETRYING;
    Retry {
        teleport: zone.map(|position| (position, task.heading)),
        flow: zone.map(|_| [8, 13]),
    }
}

/// The teardown (`0x4993E0` through `0x533CF0`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Teardown {
    Unchanged,
    /// State 7: the row cleared and the list rebuilt once.
    Cancel,
    /// State 8: restarted with the same row.
    Restart(Started),
}

/// Only a task that failed is torn down.
pub fn teardown(
    task: &mut Task,
    row: &GenericRow,
    data: &MessageData,
    progress: &mut Vec<Progress>,
    heading: u32,
) -> Teardown {
    if task.row.is_none() || task.failed == 0 {
        return Teardown::Unchanged;
    }
    match task.state {
        state::CANCELLED => {
            task.row = None;
            Teardown::Cancel
        }
        state::RETRYING => Teardown::Restart(start(task, row, data, progress, heading)),
        _ => Teardown::Unchanged,
    }
}

/// The pending globals a shop arrival copies (`863440`, `86345C`, `863464`,
/// `863460`, `863468` to `863444`, `863448`, `86344C`, `863454`, `863450`).
pub const PENDING_FROM: [u32; 5] = [0x863440, 0x86345C, 0x863464, 0x863460, 0x863468];
pub const ACTIVE_TO: [u32; 5] = [0x863444, 0x863448, 0x86344C, 0x863454, 0x863450];

/// A shop arrival's result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShopArrival {
    pub matched: bool,
    /// The values copied to the active globals, if a shop was pending
    /// (`85B948`): the latch `861E78` is set and flow 17 raised.
    pub active: Option<[u32; 5]>,
}

/// `0x514FD0`: the task's resource hash is the shop's (`+38`).
pub fn shop_arrive(
    task: &mut Task,
    row: &GenericRow,
    shop_hash: u32,
    pending: Option<[u32; 5]>,
) -> ShopArrival {
    if task.row.is_none() || row.resource_hash != shop_hash {
        return ShopArrival {
            matched: false,
            active: None,
        };
    }
    task.state = state::AT_SHOP;
    match pending {
        None => ShopArrival {
            matched: true,
            active: None,
        },
        Some(values) => {
            task.failed = 0;
            ShopArrival {
                matched: true,
                active: Some(values),
            }
        }
    }
}

/// The task's target shop entered, as `0x532B10` calls `0x514FD0` on the
/// task object (`career+0xC00`, the shop visible by `0x513110`): its
/// `85B948` test is that object's own row (`+8`), set whenever the row
/// matches, so a match always takes state 2 (the timer stopped, `0x5016A0`
/// ticks state 1 alone), clears the failure (`+0`) and raises flow 17, the
/// door's dialog opened by itself (`0x5F41E0(0x11)`). The globals it copies
/// are the port's door state. True on a match.
pub fn arrive_at_shop(task: &mut Task, row: &GenericRow, shop_hash: u32) -> bool {
    task.row == Some(row.index) && shop_arrive(task, row, shop_hash, Some([0; 5])).matched
}

/// The reward screen's modal and mode bytes (`ui + 150`, `151`, `152`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ui {
    pub complete150: bool,
    pub performance151: bool,
    pub modal152: bool,
}

/// The reward screen's events (`0x561720`).
pub mod choice {
    pub const ACCEPT: u32 = 0x0C40_7210;
    pub const BACK: u32 = 0x911A_B364;
    pub const MODAL_CANCEL: u32 = 0x1FAB_5998;
    pub const SKIP_CONFIRM: u32 = 0x34DC_1BEC;
    pub const FIT: u32 = 0xD05F_C3A3;
    pub const FINISHED: u32 = 0xC983_56BA;
    /// The skip dialog (`GenericDialog_SMALL.fng`): its body text.
    pub const SKIP_BODY: u32 = 0x20D0_D219;
}

/// The part or performance upgrade a reward fits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reward {
    /// `0x521430`: the index's bonus word (`0xC58 + 4 * index`), then the
    /// car rebuilt and saved.
    Performance { index: u32 },
    /// `0x55C230` (fit) and `0x5289F0` (career update).
    Visual { category: u32, part: u32 },
}

/// A choice event's result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChoiceResult {
    /// Accept and back are ignored while the modal is up.
    pub suppressed: bool,
    pub carousel_called: bool,
    /// Back opened the skip dialog (`GenericDialog_SMALL.fng`, confirm
    /// `34DC1BEC`, cancel and default `1FAB5998`) and disabled the screen.
    pub skip_dialog: bool,
    /// The modal was cancelled and the screen enabled again.
    pub enabled: bool,
    pub completion: Option<Completed>,
    pub reward: Option<Reward>,
    /// The delivery queued after a reward (type 8 visual, 9 performance,
    /// delay 4000), `Some(None)` when the queue was full.
    pub queue_slot: Option<Option<usize>>,
    /// Fit with nothing selected dereferences null natively.
    pub native_invalid: bool,
    /// Finishing after a completion returns to the world.
    pub return_world: bool,
}

/// `0x561720`. `selection` is the selected object's `+48` and `+4C`.
pub fn choice_event(
    task: &mut Task,
    row: &GenericRow,
    progress: &mut Vec<Progress>,
    ui: &mut Ui,
    code: u32,
    selection: Option<(u32, u32)>,
    manager: &mut Manager,
) -> ChoiceResult {
    let mut out = ChoiceResult {
        suppressed: false,
        carousel_called: true,
        skip_dialog: false,
        enabled: false,
        completion: None,
        reward: None,
        queue_slot: None,
        native_invalid: false,
        return_world: false,
    };
    if ui.modal152 && (code == choice::ACCEPT || code == choice::BACK) {
        out.suppressed = true;
        out.carousel_called = false;
        return out;
    }
    match code {
        choice::BACK => {
            ui.modal152 = true;
            out.skip_dialog = true;
        }
        choice::MODAL_CANCEL => {
            ui.modal152 = false;
            out.enabled = true;
        }
        choice::SKIP_CONFIRM => {
            ui.complete150 = true;
            out.completion = Some(complete(task, row, progress, false));
        }
        choice::FIT => {
            let Some((value48, value4c)) = selection else {
                out.native_invalid = true;
                return out;
            };
            let kind = if ui.performance151 {
                out.reward = Some(Reward::Performance { index: value48 });
                9
            } else {
                out.reward = Some(Reward::Visual {
                    category: value48,
                    part: value4c,
                });
                8
            };
            out.queue_slot = Some(manager.enqueue(4000, kind, 0));
            out.completion = Some(complete(task, row, progress, false));
            ui.complete150 = true;
        }
        choice::FINISHED if ui.complete150 => out.return_world = true,
        _ => {}
    }
    out
}

/// The resource record (career `+0x4210`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ResourceContext {
    pub active: bool,
    pub hash: u32,
    pub duration: f32,
    pub timed: bool,
    pub remaining: f32,
}

/// `0x5011C0`: a resource arrives. Active, its hash and duration are
/// stored; a positive duration enables the timer and copies the remaining
/// seconds (a zero or negative one disables it without clearing the old
/// remaining). The first arrival of a resource with a progress row whose
/// flag bit 0 is clear sets the bit and raises flow 17; returns whether it
/// did.
pub fn resource_arrive(
    context: &mut ResourceContext,
    resource: &Resource,
    progress: &mut [Progress],
    latch_861e78: bool,
) -> bool {
    let duration = f32::from_bits(u32::from_le_bytes(
        resource.raw[0x30..0x34].try_into().unwrap(),
    ));
    context.active = true;
    context.hash = resource.event_hash;
    context.duration = duration;
    context.timed = duration > 0.0;
    if duration > 0.0 {
        context.remaining = duration;
    }
    if !latch_861e78 {
        if let Some(p) = progress.iter_mut().find(|p| p.hash == resource.event_hash) {
            if p.flags5 & 1 == 0 {
                p.flags5 |= 1;
                return true;
            }
        }
    }
    false
}

/// `0x514810`: the remaining seconds, only while the game runs (`8654A4`
/// is 6), no race is on, and the resource is active and timed; a negative
/// remainder clamps to zero.
pub fn resource_tick(
    context: &mut ResourceContext,
    dt: f32,
    game_running: bool,
    race: bool,
) -> bool {
    if !game_running || race || !context.active || !context.timed {
        return false;
    }
    let wide = f64::from(context.remaining) - f64::from(dt);
    context.remaining = if wide < 0.0 { 0.0 } else { wide as f32 };
    true
}

/// What accepting a resource does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Accepted {
    /// Types 1 and 2 open `UI_ShowCase_Preview.fng` (`0x78F940`) with the
    /// scene typed by `498E10`.
    Scene,
    /// Types 3 and 4: the cover pays at once (`0x541930`/`0x541210`, N6),
    /// the progress row completes, the task completes from state 3
    /// (`0x541960`), the key is registered, the magazine reward closes and
    /// flow pops 4.
    Instant {
        cover_hash: u32,
        zone_hash: u32,
        task_completion: Completed,
    },
}

/// `0x498E70` with `0x533680`.
pub fn resource_accept(
    context: &ResourceContext,
    resource: &Resource,
    task: &mut Task,
    row: Option<&GenericRow>,
    progress: &mut Vec<Progress>,
) -> Accepted {
    if resource.kind != 3 && resource.kind != 4 {
        return Accepted::Scene;
    }
    let task_completion = match row {
        Some(row) => complete(task, row, progress, true),
        None => Completed {
            completed: false,
            list_rebuilds: 0,
        },
    };
    if let Some(p) = progress.iter_mut().find(|p| p.hash == context.hash) {
        p.state4 = 2;
        p.complete6 = 1;
    }
    Accepted::Instant {
        cover_hash: resource.key,
        zone_hash: resource.zone_hash,
        task_completion,
    }
}

/// What accepting a magazine cover pays (`0x541930` through `0x541210`,
/// N6's `car_rating::reward`): the stored Visual Rating times the stage's
/// factor, truncated, plus the resource's own cash (`+26`, signed), added to
/// the bank.
pub fn cover_reward(
    resource: &Resource,
    rating: f32,
    stage_factor: i16,
    bank: u32,
) -> crate::car_rating::Reward {
    let base_cash = i16::from_le_bytes([resource.raw[0x26], resource.raw[0x27]]);
    crate::car_rating::reward(rating, stage_factor, base_cash, bank)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::OnceLock;

    /// `0x514FD0` from the target's door (`0x532B10`): state 2, the timer
    /// held, the failure cleared; another shop or no task, nothing.
    #[test]
    fn the_target_shop_stops_the_task_and_opens_its_dialog() {
        let row = GenericRow {
            index: 3,
            file_offset: 0,
            name: "UNIQUE".to_string(),
            hash: 0x10,
            zone_hash: 0x20,
            stage: 1,
            kind: 2,
            threshold: 1,
            message_hash: 0,
            resource_hash: 0xABCD,
            seconds: 60,
            kind14: 1,
            selectors: [0; 3],
        };
        let mut task = Task {
            failed: 1,
            timer: 12.0,
            row: Some(3),
            heading: 0,
            state: state::RUNNING,
        };
        assert!(!arrive_at_shop(&mut task, &row, 0xABCE));
        assert_eq!((task.state, task.failed), (state::RUNNING, 1));
        assert!(arrive_at_shop(&mut task, &row, 0xABCD));
        assert_eq!((task.state, task.failed), (state::AT_SHOP, 0));
        let gates = TickGates::default();
        assert!(gates.allows());
        assert!(!tick(&mut task, 1.0, &gates).ticked);
        assert_eq!(task.timer, 12.0);
        let mut none = Task::default();
        assert!(!arrive_at_shop(&mut none, &row, 0xABCD));
    }

    const GLOBALB: &str = "../nfsu2/GLOBAL/GLOBALB.BUN";

    fn data() -> Option<&'static MessageData> {
        static DATA: OnceLock<Option<MessageData>> = OnceLock::new();
        DATA.get_or_init(|| MessageData::parse(&std::fs::read(GLOBALB).ok()?))
            .as_ref()
    }

    #[test]
    fn a_cover_pays_the_rating_times_the_stage_factor_and_its_own_cash() {
        let Some(data) = data() else {
            return;
        };
        let cover = data.resources.iter().find(|r| r.kind == 3).unwrap();
        let base = i16::from_le_bytes([cover.raw[0x26], cover.raw[0x27]]);
        let paid = cover_reward(cover, 5.0, 100, 1000);
        assert_eq!(paid.bonus, 500);
        assert_eq!(paid.total, 500 + i32::from(base));
        assert_eq!(paid.bank, (1000 + paid.total) as u32);
    }
}
