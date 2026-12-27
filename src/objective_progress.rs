//! The visual objectives' feed and the DVD enable (item 70, research note N14
//! step 6, `n14_resource_progress_spec.json`; `0x5331C0`, `0x5412D0`,
//! `0x525510`, `0x5243D0` through `0x524576`).
//!
//! - **The feed** (`0x5331C0`, after the Visual Rating `0x528410`): every
//!   resource of type 2 or 4 in the current stage. One whose threshold
//!   (`+3C`) the rating has reached (ordered, so a NaN has not) gets its
//!   progress entry (`512F10`: made, with an SMS for its threshold, if it
//!   was missing; an existing entry suppresses that SMS even in state 0),
//!   its state byte (`+4`) set to 2 and is scheduled (`0x5253F0`,
//!   `objective_queue::Manager::schedule`). The complete byte (`+6`) does
//!   not gate it. One it has not reached has an existing entry's state set
//!   to 0, and the greatest such threshold (a tie keeps the first) becomes
//!   the manager's rating request: byte `19` is the low eight bits of its
//!   truncation, or 0 when nothing is outstanding.
//! - **The initialisation** (`0x525510`): the first call consumes byte `0B`;
//!   if byte `0C` is clear it sets it, sends the career request
//!   `[1, 0x08000000, 0x20]` and queues a type 11; otherwise it sends
//!   `[1, 0x10, 0x20]`.
//! - **The enable** (`0x5243D0`): in the mode `850078 == 1` an effective
//!   notification code of 2 sets byte `28`, which lets a DVD be scheduled.
//!   The crib's notice, 17, sets a latch that turns a 1, 2 or 18 into 17;
//!   the shop engaged at its door rewrites it on every notice, set at a
//!   garage and clear at any other, and at Megalow a 1 is a 0
//!   ([`EnableGate::career`]).
//!
//! Progress entries are `career::Entry`: the hash, `+4` the state (here
//! `kind`) and `+6` the complete byte (`state`).

use crate::car_rating;
use crate::career::Entry;
use crate::objective_queue::{Manager, Notice, Scheduled};
use crate::sms_data::Resource;

/// What the feed did.
#[derive(Clone, Debug, PartialEq)]
pub struct Feed {
    /// The thresholds whose progress entry was newly made: each one is an
    /// SMS of trigger 14 (`sms_dispatch::Event::VisualThreshold`).
    pub sms_thresholds: Vec<i32>,
    /// Each resource scheduled: its index in the table and the result.
    pub scheduled: Vec<(usize, Scheduled)>,
    /// The greatest threshold the rating has not reached: its resource.
    pub outstanding: Option<usize>,
    /// Byte `19` as written.
    pub byte19: u8,
}

/// `0x5331C0`: N6's pass over the objectives (`car_rating::refresh`) with
/// the schedule and the manager's byte `19` this packet adds. Progress
/// entries are `career::Entry` (`kind` the state byte, `state` the complete
/// byte, which the pass neither reads nor changes).
pub fn feed(
    resources: &[Resource],
    stage: u8,
    rating: f32,
    progress: &mut Vec<Entry>,
    manager: &mut Manager,
) -> Feed {
    let rows: Vec<car_rating::Objective> = resources
        .iter()
        .enumerate()
        .map(|(index, r)| car_rating::Objective {
            index,
            hash: r.event_hash,
            kind: r.kind,
            stage: r.stage,
            base_cash: i16::from_le_bytes([r.raw[0x26], r.raw[0x27]]),
            threshold: r.threshold,
        })
        .collect();
    let before: Vec<car_rating::Entry> = progress
        .iter()
        .map(|e| car_rating::Entry {
            hash: e.hash,
            state: e.kind,
        })
        .collect();
    let pass = car_rating::refresh(&rows, rating, stage, &before);
    for (at, entry) in pass.progress.iter().enumerate() {
        match progress.get_mut(at) {
            Some(each) => each.kind = entry.state,
            None => progress.push(Entry {
                hash: entry.hash,
                kind: entry.state,
                state: 0,
            }),
        }
    }
    let mut sms_thresholds = Vec::new();
    let mut scheduled = Vec::new();
    for gate in &pass.gates {
        sms_thresholds.extend(gate.new_entry);
        if gate.dispatched {
            scheduled.push((gate.index, manager.schedule(&resources[gate.index])));
        }
    }
    manager.raw[0x19] = pass.next_threshold;
    Feed {
        sms_thresholds,
        scheduled,
        outstanding: pass.next_row,
        byte19: pass.next_threshold,
    }
}

/// [`feed`] on the progress rows as the free roam keeps them
/// (`objective_task::Progress`, the `+5` flags with them), which is what
/// `0x5011C0` reads at a photographer's zone: a DVD's row made here is what
/// lets its first arrival open the dialog by itself. The port's save keeps
/// the DVD rows' first-arrival bit (`+5` bit 0) as the list `arrived`, the
/// bit's record: each DVD row takes it from there, so one made again after
/// a relaunch has it back and a career loaded over another has its own; the
/// feed leaves every other row (a magazine's, its task's) as it was.
///
/// A DVD done (`done`, the save's `won`: its progress row's `+6` 1,
/// `0x533680`) has its row in the original's save, made when its threshold
/// was first met: the pass finds it and sends nothing (`0x5331C0` sends
/// only for a row it makes). The port's rows start empty at each launch, so
/// a done DVD's row is made here first, complete, and its message is never
/// sent again, whatever the messages kept.
pub fn feed_rows(
    resources: &[Resource],
    stage: u8,
    rating: f32,
    progress: &mut Vec<crate::objective_task::Progress>,
    arrived: &[u32],
    done: &[u32],
    manager: &mut Manager,
) -> Feed {
    for resource in resources.iter().filter(|r| matches!(r.kind, 2 | 4)) {
        let hash = resource.event_hash;
        if done.contains(&hash) && !progress.iter().any(|row| row.hash == hash) {
            progress.push(crate::objective_task::Progress {
                hash,
                state4: 0,
                flags5: u8::from(arrived.contains(&hash)),
                complete6: 1,
            });
        }
    }
    let mut entries: Vec<Entry> = progress
        .iter()
        .map(|row| Entry {
            hash: row.hash,
            kind: row.state4,
            state: row.complete6,
        })
        .collect();
    let fed = feed(resources, stage, rating, &mut entries, manager);
    for (at, entry) in entries.iter().enumerate() {
        match progress.get_mut(at) {
            Some(row) => row.state4 = entry.kind,
            None => progress.push(crate::objective_task::Progress {
                hash: entry.hash,
                state4: entry.kind,
                flags5: 0,
                complete6: entry.state,
            }),
        }
    }
    for row in progress.iter_mut() {
        let dvd = resources
            .iter()
            .any(|r| r.event_hash == row.hash && matches!(r.kind, 2 | 4));
        if dvd {
            row.flags5 = (row.flags5 & !1) | u8::from(arrived.contains(&row.hash));
        }
    }
    fed
}

/// `0x525510`'s outcome.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Initialised {
    /// The career request sent, if this was the first call.
    pub request: Option<[u32; 3]>,
    pub callback_sent: bool,
    pub queue_slot: Option<usize>,
}

/// `0x525510`. `callbacks` is whether the owner and its handle are there.
pub fn initialise_dvd(manager: &mut Manager, callbacks: bool) -> Initialised {
    if manager.raw[0x0B] != 0 {
        return Initialised {
            request: None,
            callback_sent: false,
            queue_slot: None,
        };
    }
    let old = manager.raw[0x0C];
    manager.raw[0x0B] = 1;
    let (request, queue_slot) = if old == 0 {
        manager.raw[0x0C] = 1;
        (
            [1, 0x0800_0000, 0x20],
            manager.enqueue(crate::objective_queue::TICKS_PER_SECOND as i32, 11, 0),
        )
    } else {
        ([1, 0x10, 0x20], None)
    };
    Initialised {
        request: Some(request),
        callback_sent: callbacks,
        queue_slot,
    }
}

/// The globals `0x5243D0` reads before it writes byte `28`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EnableGate {
    /// `850078`, 1 in free roam.
    pub mode: u32,
    /// A zone engaged (`863444`), copied by every engage from the zone the
    /// car is in (`0x500B00`), a shop's door among them.
    pub active_objective: bool,
    /// Its shop (`86344C`), none at a race's zone.
    pub shop_present: bool,
    /// The shop's kind (`+50`).
    pub shop_kind: u8,
    /// The shop's hash (`+38`).
    pub shop_hash: u32,
    /// The special-shop latch, which a notification of 17 sets.
    pub special_shop_latch: u32,
}

impl EnableGate {
    /// The gate on Career with the latch as it stands and the shop entered
    /// through its door, its record's type (`+50`) and hash (`+38`): none in
    /// the crib with no door (a race's Return to World Map).
    pub fn career(latch: u32, shop: Option<(u8, u32)>) -> Self {
        let (shop_kind, shop_hash) = shop.unwrap_or_default();
        Self {
            mode: 1,
            active_objective: shop.is_some(),
            shop_present: shop.is_some(),
            shop_kind,
            shop_hash,
            special_shop_latch: latch,
        }
    }
}

/// The enable's outcome.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Enabled {
    pub effective: u32,
    pub special_shop_latch: u32,
    pub wrote: bool,
}

/// The shop whose notification 1 is dropped (`0x7FC8D0D0`).
pub const SPECIAL_SHOP: u32 = 0x7FC8_D0D0;

/// `0x5243D0` through `0x524576`: the effective notification code, and
/// byte `28` when it is 2. The rest of the notification rules are the
/// settled dispatcher's.
pub fn enable(manager: &mut Manager, requested: u32, gate: &EnableGate) -> Enabled {
    if gate.mode != 1 {
        return Enabled {
            effective: requested,
            special_shop_latch: gate.special_shop_latch,
            wrote: false,
        };
    }
    let mut code = requested;
    let mut special = gate.special_shop_latch;
    if code == 17 {
        special = 1;
    }
    if gate.active_objective && gate.shop_present {
        special = u32::from(gate.shop_kind == 0);
        if gate.shop_hash == SPECIAL_SHOP && code == 1 {
            code = 0;
        }
    }
    if special != 0 && matches!(code, 1 | 2 | 18) {
        code = 17;
    }
    let wrote = code == 2;
    if wrote {
        manager.raw[0x28] = 1;
    }
    Enabled {
        effective: code,
        special_shop_latch: special,
        wrote,
    }
}

/// `0x5243D0` whole, on Career only: the code `enable` makes of the
/// screen's, then its notice.
pub fn notice(manager: &mut Manager, requested: u32, gate: &EnableGate) -> (Enabled, Notice) {
    let enabled = enable(manager, requested, gate);
    if gate.mode != 1 {
        return (enabled, Notice::default());
    }
    (enabled, manager.notice(enabled.effective))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sms_data::MessageData;

    const GLOBALB: &str = "../nfsu2/GLOBAL/GLOBALB.BUN";

    fn data() -> Option<MessageData> {
        MessageData::parse(&std::fs::read(GLOBALB).ok()?)
    }

    /// The original's thresholds by stage: the visual DVDs.
    #[test]
    fn the_original_visual_resources_have_thresholds() {
        let Some(data) = data() else {
            return;
        };
        let visual: Vec<&Resource> = data
            .resources
            .iter()
            .filter(|r| r.kind == 2 || r.kind == 4)
            .collect();
        assert!(!visual.is_empty());
        assert!(visual.iter().all(|r| r.threshold >= 1.0));
        // A tie at a stage's greatest threshold keeps the first resource.
        let mut manager = Manager::default();
        let mut progress = Vec::new();
        let stage = visual[0].stage;
        let same: Vec<Resource> = visual
            .iter()
            .filter(|r| r.stage == stage)
            .map(|r| (*r).clone())
            .collect();
        let top = same.iter().map(|r| r.threshold).fold(f32::MIN, f32::max);
        let first_top = same.iter().position(|r| r.threshold == top).unwrap();
        let got = feed(&same, stage, 0.0, &mut progress, &mut manager);
        assert_eq!(got.outstanding, Some(first_top));
    }

    /// The feed on the free roam's rows: a met DVD's row made in state 2,
    /// its first arrival opening the dialog once (`0x5011C0`); a relaunch's
    /// row taking the saved bit back; an unmet one making no row; a
    /// magazine's row left alone; a rating fallen closing the row (state 0).
    #[test]
    fn the_feed_makes_the_rows_a_first_arrival_reads() {
        use crate::objective_task::{resource_arrive, Progress, ResourceContext};
        let Some(data) = data() else {
            return;
        };
        let dvd = data
            .resources
            .iter()
            .find(|r| r.kind == 2 && r.stage == 2)
            .unwrap()
            .clone();
        let magazine = Progress {
            hash: 0x1234_5678,
            state4: 2,
            flags5: 0,
            complete6: 0,
        };
        let mut manager = Manager::default();
        // Unmet: no row, so an arrival opens nothing.
        let mut rows = vec![magazine];
        let got = feed_rows(
            &data.resources,
            2,
            dvd.threshold - 1.0,
            &mut rows,
            &[],
            &[],
            &mut manager,
        );
        assert!(!got.sms_thresholds.contains(&(dvd.threshold as i32)));
        assert!(!rows.iter().any(|p| p.hash == dvd.event_hash));
        let mut context = ResourceContext::default();
        assert!(!resource_arrive(&mut context, &dvd, &mut rows, false));
        // Met: the row in state 2, the SMS's threshold told once.
        let got = feed_rows(
            &data.resources,
            2,
            dvd.threshold,
            &mut rows,
            &[],
            &[],
            &mut manager,
        );
        assert!(got.sms_thresholds.contains(&(dvd.threshold as i32)));
        assert_eq!(rows[0], magazine);
        let row = *rows.iter().find(|p| p.hash == dvd.event_hash).unwrap();
        assert_eq!((row.state4, row.flags5, row.complete6), (2, 0, 0));
        // The first arrival opens the dialog, a pending flow holds it, the
        // second opens nothing.
        assert!(!resource_arrive(&mut context, &dvd, &mut rows, true));
        assert!(resource_arrive(&mut context, &dvd, &mut rows, false));
        assert!(!resource_arrive(&mut context, &dvd, &mut rows, false));
        // Again at the same rating, the arrival in the save's list: no new
        // row, no SMS, the bit kept.
        let saved = [dvd.event_hash];
        let again = feed_rows(
            &data.resources,
            2,
            dvd.threshold,
            &mut rows,
            &saved,
            &[],
            &mut manager,
        );
        assert!(!again.sms_thresholds.contains(&(dvd.threshold as i32)));
        let row = *rows.iter().find(|p| p.hash == dvd.event_hash).unwrap();
        assert_eq!((row.state4, row.flags5), (2, 1));
        // The rating fallen: the row closes and stays.
        feed_rows(
            &data.resources,
            2,
            dvd.threshold - 1.0,
            &mut rows,
            &saved,
            &[],
            &mut manager,
        );
        let row = *rows.iter().find(|p| p.hash == dvd.event_hash).unwrap();
        assert_eq!((row.state4, row.flags5), (0, 1));
        assert_eq!(rows[0], magazine);
        // Another career's save, which has not arrived: the bit cleared.
        feed_rows(
            &data.resources,
            2,
            dvd.threshold,
            &mut rows,
            &[],
            &[],
            &mut manager,
        );
        let row = *rows.iter().find(|p| p.hash == dvd.event_hash).unwrap();
        assert_eq!((row.state4, row.flags5), (2, 0));
        // A relaunch: the row made again takes the saved bit back.
        let mut fresh = Vec::new();
        feed_rows(
            &data.resources,
            2,
            dvd.threshold,
            &mut fresh,
            &[dvd.event_hash],
            &[],
            &mut Manager::default(),
        );
        let row = *fresh.iter().find(|p| p.hash == dvd.event_hash).unwrap();
        assert_eq!((row.state4, row.flags5), (2, 1));
        assert!(!resource_arrive(&mut context, &dvd, &mut fresh, false));
    }

    /// A DVD done, after a relaunch (the rows empty): its row made complete
    /// from the save's `won`, so a pass at its threshold sends nothing and
    /// leaves it complete (`0x5331C0` sends only for a row it makes; the
    /// original's row is in its save). Another DVD of the stage, not done,
    /// is sent as before.
    #[test]
    fn a_done_dvd_sends_nothing_after_a_relaunch() {
        let Some(data) = std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN")
            .ok()
            .and_then(|bytes| MessageData::parse(&bytes))
        else {
            return;
        };
        let dvds: Vec<Resource> = data
            .resources
            .iter()
            .filter(|r| matches!(r.kind, 2 | 4) && r.stage == 3)
            .cloned()
            .collect();
        assert_eq!(dvds.len(), 2);
        let top = dvds.iter().map(|r| r.threshold).fold(0.0, f32::max);
        let mut rows = Vec::new();
        let got = feed_rows(
            &data.resources,
            3,
            top,
            &mut rows,
            &[],
            &[dvds[0].event_hash],
            &mut Manager::default(),
        );
        assert_eq!(got.sms_thresholds, [dvds[1].threshold as i32]);
        let done = *rows.iter().find(|p| p.hash == dvds[0].event_hash).unwrap();
        assert_eq!((done.state4, done.complete6), (2, 1));
        let open = *rows.iter().find(|p| p.hash == dvds[1].event_hash).unwrap();
        assert_eq!((open.state4, open.complete6), (2, 0));
    }
}
