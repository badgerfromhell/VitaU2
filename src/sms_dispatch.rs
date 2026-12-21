//! What sends a message, and when its popup shows (item 70, research note N14
//! step 3, `n14_dispatch_spec.json`; `0x529750` to `0x529C40`,
//! `0x501370`, `0x533A90`, `0x533B40`).
//!
//! A definition's trigger (`sms_data::MessageDef::trigger`, `+2`) names the
//! career event that sends it, its parameters the event's key:
//!
//! | trigger | event | parameters |
//! |---|---|---|
//! | 1 | a race completed | `p0` or `p1` is the race's hash |
//! | 2 | a shop entered | `p0` or `p1` is the shop's hash |
//! | 3 | the timer | `p0`, unsigned, below the career time |
//! | 4 | an outrun started in a career (`0x607180`) | none |
//! | 5, 6 | a race result | a win, a loss |
//! | 7 | a resource | `p0` or `p1` is the first progress entry's resource, in state 2 and not complete |
//! | 8 | any shop | none |
//! | 9, 10, 12 | a race completed | `p0` is the stage in the high half and the count in the low: the sponsor's four, the ten, the thirty-five |
//! | 13 | the generic factory (`0x5338C0`) | none |
//! | 14 | a visual threshold reached | `p0` is the threshold |
//! | 15 | a zone entered | `p0` is the zone's hash |
//!
//! Each event walks every definition in the file's order and appends the
//! ones it selects (`sms_manager::Manager::append_plain` refuses one
//! retained already). The automatic popup (`0x529750`'s tail) takes the
//! first retained message whose definition pops up by itself and whose
//! popup byte is clear, shows it only where the globals allow, and then
//! marks every retained automatic definition (`0x514C70`).

use crate::sms_data::{make, Counters, MessageData, MessageDef};
use crate::sms_manager::Manager;

/// The counts a completed race reads from a stage's block: the sponsor's
/// four, the ten, the thirty-five.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StageCounts {
    pub four: u32,
    pub ten: u32,
    pub thirty_five: u32,
}

/// A career event as the natives pass it to the selectors.
pub enum Event<'a> {
    /// The career time, in seconds (`0x529750`).
    Timer(f32),
    /// `0x529B50`, from `0x532E30`, which `0x607180` alone calls with the
    /// session a career (`0x850078` 1): the start of an outrun (free roam's
    /// race made kind 7, its flag `+0x30C` set at an encounter,
    /// `0x6076D0`). Until 2026-12-10 the port sent it at each stage
    /// change, which calls nothing of the messages (`0x528320`).
    OutrunStart,
    /// `0x529BD0`: a race result; the argument is nonzero for a win.
    Result { won: u32 },
    /// `0x529860`: the shop entered, by its hash (`+0x38`).
    Shop { hash: u32 },
    /// `0x529920` through `0x501370`: the race's hash, and the counts of a
    /// stage. Types 9, 10 and 12 each read the stage their parameter's high
    /// half names (`0x5013A2`, `0x501400`, `0x501433`: the block at
    /// `0x862018 + 0x104 x (p0 >> 16)`), never the current one; until
    /// 2026-12-10 types 10 and 12 read the current stage's, so a later
    /// stage's unlock messages (`SMS_UNLOCK_30`, stage 4's first win) came
    /// with stage 1's wins.
    RaceComplete {
        hash: u32,
        counts: &'a dyn Fn(u32) -> StageCounts,
    },
    /// `0x5299B0`: the visual rating's threshold, `trunc(resource + 3C)`.
    VisualThreshold(u32),
    /// `0x529C40`: a zone entered, by `+0x30`.
    Zone {
        hash: u32,
        /// The zone record is not null.
        present: bool,
        /// It is the zone the manager saw last (`+0x1410`).
        same_as_last: bool,
    },
    /// `0x529A40`: a resource's hash, and the first progress entry of the
    /// resource (its state at `+4` and its complete byte at `+6`), if any.
    Resource {
        hash: u32,
        progress: Option<(u8, u8)>,
    },
    /// Any other event: nothing here selects.
    Other,
}

/// Whether a definition is selected by an event (the native tests, one
/// definition at a time).
pub fn selects(definition: &MessageDef, event: &Event) -> bool {
    let p = definition.parameters;
    match (definition.trigger, event) {
        (3, Event::Timer(time)) => (p[0] as f32) < *time,
        (4, Event::OutrunStart) => true,
        (5, Event::Result { won }) => *won != 0,
        (6, Event::Result { won }) => *won == 0,
        (2, Event::Shop { hash }) => *hash == p[0] || *hash == p[1],
        (8, Event::Shop { .. }) => true,
        (1, Event::RaceComplete { hash, .. }) => *hash == p[0] || *hash == p[1],
        (9 | 10 | 12, Event::RaceComplete { counts, .. }) => {
            let need = p[0] & 0xFFFF;
            let stage = counts(p[0] >> 16);
            let have = match definition.trigger {
                9 => stage.four,
                10 => stage.ten,
                _ => stage.thirty_five,
            };
            need <= have
        }
        (14, Event::VisualThreshold(value)) => *value == p[0],
        (
            15,
            Event::Zone {
                hash,
                present,
                same_as_last,
            },
        ) => *present && !*same_as_last && *hash == p[0],
        (7, Event::Resource { hash, progress }) => {
            (*hash == p[0] || *hash == p[1])
                && progress.is_some_and(|(state, complete)| state == 2 && complete != 1)
        }
        _ => false,
    }
}

/// Every definition an event selects, in the file's order, appended to the
/// manager. Returns the indices appended (a retained or a buffer-full one is
/// not). A zone arrival uses [`zone_arrival`] instead: it stops at the first.
pub fn deliver(manager: &mut Manager, data: &MessageData, event: &Event) -> Vec<usize> {
    let mut appended = Vec::new();
    for (index, definition) in data.messages.iter().enumerate() {
        if selects(definition, event) && manager.append_plain(index).is_some() {
            appended.push(index);
        }
    }
    appended
}

/// `0x529C40`: a zone entered. Nothing when the zone is null or the last
/// the manager saw; otherwise the first type 15 definition with the zone's
/// hash, which is appended unless retained, and returned even when a full
/// buffer refused it. A retained one returns nothing.
pub fn zone_arrival(manager: &mut Manager, data: &MessageData, zone: Option<u32>) -> Option<usize> {
    let zone = zone?;
    if manager.last_zone == zone {
        return None;
    }
    let index = data
        .messages
        .iter()
        .position(|d| d.trigger == 15 && d.parameters[0] == zone)?;
    if manager.retained(index) {
        return None;
    }
    manager.append_plain(index);
    Some(index)
}

/// `0x529750`'s timer half: the type 3 definitions whose threshold is
/// below the career time, appended unless retained.
pub fn timer(manager: &mut Manager, data: &MessageData, time: f32) -> Vec<usize> {
    deliver(manager, data, &Event::Timer(time))
}

/// A generic row's kind: 0 fires on the thirty-five wins' count
/// (`0x533B40`), 2 on a result's encounter count (`0x533A90`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GenericKind {
    Wins,
    Encounters,
}

/// What a generic row did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GenericFired {
    pub row: usize,
    /// The message appended (`None` when the row's message hash resolves to
    /// nothing, or the manager refused it).
    pub appended: Option<usize>,
    /// The row also schedules its resource (`0x5253F0`): a type 3 or 4
    /// row; the resource is `resource_hash`'s.
    pub objective: bool,
}

/// `0x533B40` (kind 0, the thirty-five wins' count of the current stage) and
/// `0x533A90` (kind 2, the stage's encounter count, only after a result of
/// nonzero argument): the rows of the current stage whose count is exact
/// make their message (`0x5338C0`) and, for a shoot, schedule their resource.
pub fn generic_fire(
    manager: &mut Manager,
    data: &MessageData,
    counters: &mut Counters,
    kind: GenericKind,
    stage: i32,
    count: i32,
    result_nonzero: bool,
) -> Vec<GenericFired> {
    let wanted = match kind {
        GenericKind::Wins => 0,
        GenericKind::Encounters => {
            if !result_nonzero {
                return Vec::new();
            }
            2
        }
    };
    let mut fired = Vec::new();
    for row in &data.generic {
        if row.kind != wanted || i32::from(row.stage) != stage || i32::from(row.threshold) != count
        {
            continue;
        }
        let mut appended = None;
        if let Some(made) = make(data, row, *counters) {
            *counters = made.counters;
            appended = manager.append_made(&made);
        }
        fired.push(GenericFired {
            row: row.index,
            appended,
            objective: row.kind14 == 3 || row.kind14 == 4,
        });
    }
    fired
}

/// The globals the automatic popup needs (`0x529750`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PopupGate {
    /// The flow object (`8900D8`) exists.
    pub flow_present: bool,
    /// Its kind: 4 is free roam.
    pub flow: u32,
    /// `8654A4`: the world's state, 6 running.
    pub world: u32,
    /// `863444` and `86344C`: either zero.
    pub transition_a: u32,
    pub transition_b: u32,
    /// `850078`.
    pub mode: u32,
    /// `89E7B0`: a race under way.
    pub race: u32,
}

impl PopupGate {
    pub fn allows(&self) -> bool {
        self.flow_present
            && self.flow == 4
            && self.world == 6
            && (self.transition_a == 0 || self.transition_b == 0)
            && self.mode == 1
            && self.race == 0
    }
}

/// What the popup did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Popup {
    /// The first retained automatic message not yet shown.
    pub candidate: Option<usize>,
    /// The flow message (13) was sent: the notification is cleared and every
    /// automatic entry is marked shown.
    pub emitted: bool,
}

/// `0x529750`'s tail with `0x529700` and `0x514C70`.
pub fn popup(manager: &mut Manager, data: &MessageData, gate: &PopupGate) -> Popup {
    let candidate = manager.entries.iter().position(|e| {
        data.messages
            .get(e.definition)
            .is_some_and(|d| d.automatic_popup == 1)
            && e.flags.popup_shown == 0
    });
    let emitted = candidate.is_some() && gate.allows();
    if emitted {
        manager.notification = 0;
        manager.mark_popups_shown(data);
    }
    Popup { candidate, emitted }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sms_manager::{Entry, Flags};

    const GLOBALB: &str = "../nfsu2/GLOBAL/GLOBALB.BUN";

    fn data() -> Option<MessageData> {
        MessageData::parse(&std::fs::read(GLOBALB).ok()?)
    }

    /// The trigger populations the packet counted.
    #[test]
    fn the_original_trigger_populations() {
        let Some(data) = data() else {
            return;
        };
        let mut counts = [0usize; 16];
        for m in &data.messages {
            counts[m.trigger as usize] += 1;
        }
        assert_eq!(counts[3], 4);
        assert_eq!(counts[4], 1);
        assert_eq!((counts[5], counts[6]), (1, 1));
        assert_eq!(counts[2], 3);
        assert_eq!(counts[12], 41);
        assert_eq!(counts[10], 30);
        assert_eq!(counts[9], 5);
        assert_eq!(counts[1], 1);
        assert_eq!(counts[13], 28);
        assert_eq!(counts[14], 10);
        assert_eq!(counts[15], 42);
        assert_eq!((counts[7], counts[8]), (0, 0));
    }

    #[test]
    fn a_popup_candidate_ignores_read_and_deleted() {
        let Some(data) = data() else {
            return;
        };
        let automatic = data
            .messages
            .iter()
            .position(|m| m.automatic_popup == 1)
            .unwrap();
        let mut manager = Manager::default();
        manager.append_plain(automatic);
        manager.delete(0);
        let gate = PopupGate {
            flow_present: true,
            flow: 4,
            world: 6,
            transition_a: 0,
            transition_b: 1,
            mode: 1,
            race: 0,
        };
        let popup = popup(&mut manager, &data, &gate);
        assert!(popup.emitted);
        assert_eq!(popup.candidate, Some(0));
        assert_eq!(manager.entries[0].flags.popup_shown, 1);
        assert_eq!(manager.notification, 0);
    }

    #[test]
    fn a_timer_sends_once_and_a_zone_stops_at_the_first() {
        let Some(data) = data() else {
            return;
        };
        let mut manager = Manager::default();
        let timers: Vec<&MessageDef> = data.messages.iter().filter(|m| m.trigger == 3).collect();
        assert_eq!(timers.len(), 4);
        let first = timers.iter().map(|m| m.parameters[0]).min().unwrap();
        // Exactly at a threshold sends nothing, one past sends it.
        assert!(timer(&mut manager, &data, first as f32).is_empty());
        let sent = timer(&mut manager, &data, first as f32 + 1.0);
        assert!(!sent.is_empty());
        // Again: retained, nothing new.
        assert!(timer(&mut manager, &data, first as f32 + 1.0).is_empty());
        // A zone.
        let zone = data.messages.iter().find(|m| m.trigger == 15).unwrap();
        let zone_hash = zone.parameters[0];
        assert_eq!(zone_arrival(&mut manager, &data, None), None);
        let index = zone_arrival(&mut manager, &data, Some(zone_hash)).unwrap();
        assert_eq!(data.messages[index].trigger, 15);
        assert!(manager.retained(index));
        // Retained already: nothing.
        assert_eq!(zone_arrival(&mut manager, &data, Some(zone_hash)), None);
        // The zone the manager saw last: nothing.
        manager.last_zone = zone_hash;
        assert_eq!(zone_arrival(&mut manager, &data, Some(zone_hash)), None);
        // A full buffer still returns the definition.
        let mut full = Manager::default();
        for i in 0..crate::sms_manager::CAPACITY {
            full.append_plain(usize::MAX - i);
        }
        assert_eq!(
            zone_arrival(&mut full, &data, Some(zone_hash)),
            Some(
                data.messages
                    .iter()
                    .position(|m| m.trigger == 15 && m.parameters[0] == zone_hash)
                    .unwrap()
            )
        );
    }
}
