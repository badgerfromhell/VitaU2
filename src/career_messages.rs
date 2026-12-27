//! The career's messages and objectives as the runtime holds them (item 70,
//! research note N14): the original's records (`sms_data`), the retained
//! message manager (`sms_manager`), the objective manager (`objective_queue`)
//! and the factory's two counters, with one method for each career event that
//! sends a message and the save's two blobs.
//!
//! Nothing here draws. The mailbox (`sms_mailbox`, `sms_display`), the
//! objective dialogues (`objective_dialogue`) and the reward screen
//! (`objective_task`, `reward_choices`) are rules a screen asks of this; the
//! screens are the front end's, and the events below are called where the
//! career's own code calls them in the original:
//!
//! | method | native | when |
//! |---|---|---|
//! | [`CareerMessages::race_result`] | `0x529BD0` through `0x541320` | a race ended, won or not |
//! | [`CareerMessages::race_complete`] | `0x529920` | a race was won and its progress marked |
//! | [`CareerMessages::outrun_start`] | `0x529B50` through `0x532E30` | an outrun started in a career (`0x607180`) |
//! | [`CareerMessages::shop_entered`] | `0x529860` | the player entered a shop |
//! | [`CareerMessages::zone_entered`] | `0x529C40` | a free-roam zone was entered |
//! | [`CareerMessages::timer`] | `0x529750` | every update, with the career's time |
//! | [`CareerMessages::visual_threshold`] | `0x5299B0` | the visual feed met a new threshold |
//! | [`CareerMessages::popup`] | `0x529750`'s tail | every update, with the globals |
//!
//! The counts a completed race reads (`StageCounts`: the sponsor's four, the
//! ten and the thirty-five wins of a stage) are the career's own progress
//! (O8, not yet a state of the port); a caller that has none passes a
//! closure answering zero and the count-triggered messages wait.

use crate::objective_queue::Manager as Objectives;
use crate::savegame::{SaveGame, MESSAGE_WIRE_BYTES, OBJECTIVE_BYTES};
use crate::sms_data::{Counters, MessageData};
use crate::sms_dispatch::{self as dispatch, Event, Popup, PopupGate, StageCounts};
use crate::sms_manager::Manager as Messages;

/// The career's messages and objectives.
#[derive(Clone, Debug)]
pub struct CareerMessages {
    pub data: MessageData,
    pub messages: Messages,
    pub objectives: Objectives,
    pub counters: Counters,
}

impl CareerMessages {
    pub fn new(data: MessageData) -> Self {
        Self {
            data,
            messages: Messages::default(),
            objectives: Objectives::default(),
            counters: Counters::default(),
        }
    }

    /// From `GLOBALB.BUN`, or `None` without a career container.
    pub fn from_globalb(globalb: &[u8]) -> Option<Self> {
        MessageData::parse(globalb).map(Self::new)
    }

    /// A new career (`0x532830`): the messages and the objective manager are
    /// reset, their holes kept.
    pub fn new_career(&mut self) {
        crate::career_reset::reset_messages(&mut self.messages);
        crate::career_reset::reset_objectives(&mut self.objectives);
    }

    /// Takes the save's blobs. A blob the file does not hold leaves the
    /// state as it was; messages whose definition is gone are dropped by the
    /// restore (`0x514E80`).
    pub fn restore(&mut self, save: &SaveGame) {
        if save.messages.len() == MESSAGE_WIRE_BYTES {
            self.messages.from_wire(&save.messages, &self.data);
        }
        if let Some(objectives) = Objectives::from_bytes(&save.objectives) {
            self.objectives = objectives;
        }
    }

    /// Gives the save its two blobs (`0x5014F0` and the manager's bytes).
    pub fn store(&self, save: &mut SaveGame) {
        save.messages = self.messages.to_wire(&self.data);
        save.objectives = self.objectives.raw.to_vec();
        debug_assert_eq!(save.objectives.len(), OBJECTIVE_BYTES);
    }

    /// The factory's two text counters (`0x86420C`, `0x864210`) for the
    /// runtime's next start (`boot_request::Carried::sms`): the original's
    /// run on from race to race and are in no save.
    pub fn counted(&self) -> [u32; 2] {
        [self.counters.visual, self.counters.magazine]
    }

    /// [`Self::counted`] taken on after a start of the runtime's own.
    pub fn count_from(&mut self, [visual, magazine]: [u32; 2]) {
        self.counters = Counters { visual, magazine };
    }

    /// `0x533890`: the message of a name (`0x501310`, its name's hash)
    /// added unless it is retained already (`0x514CB0`, `0x5295F0`); the
    /// entry's index, `None` when there was none to add.
    /// Whether the message of the name hash is retained and read (`None`
    /// when not retained).
    pub fn named_read(&self, hash: u32) -> Option<bool> {
        let definition = self.data.messages.iter().position(|m| m.hash == hash)?;
        self.messages
            .entries
            .iter()
            .find(|e| e.definition == definition)
            .map(|e| e.flags.read != 0)
    }

    pub fn deliver_named(&mut self, hash: u32) -> Option<usize> {
        let definition = self.data.messages.iter().position(|m| m.hash == hash)?;
        self.messages.append_plain(definition)
    }

    fn deliver(&mut self, event: &Event) -> Vec<usize> {
        dispatch::deliver(&mut self.messages, &self.data, event)
    }

    /// `0x529BD0`, from the outrun's award `0x541320` alone (`0x5F8490`):
    /// an outrun ended; a win sends the trigger 5 messages
    /// (`SMS_OUTRUN_VICTORY`, `0xB0A4BB8D`), a loss the trigger 6
    /// (`SMS_OUTRUN_DEFEAT`, `0xF25C4AE6`). A career race sends neither.
    pub fn race_result(&mut self, won: bool) -> Vec<usize> {
        self.deliver(&Event::Result {
            won: u32::from(won),
        })
    }

    /// `0x529920`: a race won, by its hash. The counts answer for the stage
    /// each count-triggered definition names (`0x501370`).
    pub fn race_complete(&mut self, hash: u32, counts: &dyn Fn(u32) -> StageCounts) -> Vec<usize> {
        self.deliver(&Event::RaceComplete { hash, counts })
    }

    /// `0x532E30` from `0x607180`: an outrun started in a career; its one
    /// definition, `SMS_OUTRUN_INTRO`, unless retained. A stage's advance
    /// (`0x528320`) sends nothing.
    pub fn outrun_start(&mut self) -> Vec<usize> {
        self.deliver(&Event::OutrunStart)
    }

    /// `0x529860`: a shop entered, by its hash.
    pub fn shop_entered(&mut self, hash: u32) -> Vec<usize> {
        self.deliver(&Event::Shop { hash })
    }

    /// `0x528980`'s test for a tip zone: its first trigger 15 definition
    /// (`0x514E10`) exists and is not in the manager yet (`0x514CB0`), read
    /// or deleted alike (N77).
    pub fn tip_waiting(&self, zone: u32) -> bool {
        self.data
            .messages
            .iter()
            .position(|d| d.trigger == 15 && d.parameters[0] == zone)
            .is_some_and(|index| !self.messages.retained(index))
    }

    /// A definition's reward (`+0xC`), which a tip zone's delivery adds to
    /// the bank (`0x532D40`).
    pub fn reward(&self, definition: usize) -> u32 {
        self.data
            .messages
            .get(definition)
            .map_or(0, |d| d.parameters[1])
    }

    /// `0x529C40`, from `0x532D40` each frame of a career's free roam with
    /// the first tip zone the car stands in (`0x5EB10E`): the definition
    /// sent. A car standing in a zone sends nothing again because the
    /// definition is retained (`0x514CB0`), read or deleted alike. The
    /// manager's last zone (`+0x1410`) is compared but never written past
    /// the career's reset (`0x5328F1` is the one store in the executable),
    /// so it is left as the reset leaves it.
    pub fn zone_entered(&mut self, zone: Option<u32>) -> Option<usize> {
        dispatch::zone_arrival(&mut self.messages, &self.data, zone)
    }

    /// `0x529750`: the timer messages whose threshold the career's time
    /// (seconds) has passed.
    pub fn timer(&mut self, seconds: f32) -> Vec<usize> {
        dispatch::timer(&mut self.messages, &self.data, seconds)
    }

    /// `0x5299B0`: the visual rating's feed met a new threshold.
    pub fn visual_threshold(&mut self, threshold: u32) -> Vec<usize> {
        self.deliver(&Event::VisualThreshold(threshold))
    }

    /// The generic rows at an exact count of the current stage (`0x533B40`
    /// after a win, `0x533A90` after a result): the messages they make and
    /// the rows that also schedule their resource.
    pub fn generic(
        &mut self,
        kind: dispatch::GenericKind,
        stage: i32,
        count: i32,
        result_nonzero: bool,
    ) -> Vec<dispatch::GenericFired> {
        dispatch::generic_fire(
            &mut self.messages,
            &self.data,
            &mut self.counters,
            kind,
            stage,
            count,
            result_nonzero,
        )
    }

    /// `0x529750`'s tail: the automatic popup, where the globals allow.
    pub fn popup(&mut self, gate: &PopupGate) -> Popup {
        dispatch::popup(&mut self.messages, &self.data, gate)
    }

    /// The unread messages (the envelope's count).
    pub fn unread(&self) -> u32 {
        self.messages.pending_count()
    }

    /// The envelope is flashing: a message arrived and no popup has shown.
    pub fn flashing(&self) -> bool {
        self.messages.notification != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GLOBALB: &str = "../nfsu2/GLOBAL/GLOBALB.BUN";

    /// `0x533B40` after a win (the push's group 16): a stage's DVD shoot
    /// rows fire at an exact count of its wins and schedule their
    /// resource; one more win fires nothing (stage 3 at 2, not 3; stage 5
    /// at 9).
    #[test]
    fn a_stages_win_milestone_fires_at_its_exact_count() {
        let Some(bytes) = std::fs::read(GLOBALB).ok() else {
            return;
        };
        let Some(mut c) = CareerMessages::from_globalb(&bytes) else {
            return;
        };
        let at_two = c.generic(dispatch::GenericKind::Wins, 3, 2, true);
        assert!(at_two.iter().any(|f| f.objective), "{at_two:?}");
        assert!(c
            .generic(dispatch::GenericKind::Wins, 3, 3, true)
            .is_empty());
        assert!(c
            .generic(dispatch::GenericKind::Wins, 5, 9, true)
            .iter()
            .any(|f| f.objective));
    }

    /// The magazines' texts take turns over the runtime's own starts
    /// between races, as over the original's one run (`0x864210`, which
    /// nothing resets): stage 3's two messages, a start between them, read
    /// 1 then 2.
    #[test]
    fn the_magazines_texts_take_turns_over_a_start() {
        let Some(mut c) = career() else {
            return;
        };
        let mut bodies = Vec::new();
        for wins in 0..=35 {
            for fired in c.generic(dispatch::GenericKind::Wins, 3, wins, true) {
                let entry = fired.appended.map(|at| c.messages.entries[at].body);
                bodies.push(entry);
            }
            let mut save = SaveGame::default();
            c.store(&mut save);
            let carried = crate::boot_request::Carried {
                sms: c.counted(),
                ..crate::boot_request::Carried::START
            };
            c = career().unwrap();
            c.restore(&save);
            c.count_from(crate::boot_request::Carried::parse(&carried.format()).sms);
        }
        let magazine =
            |n: u32| crate::car_materials::bstring_hash(&format!("SMS_MAG_GENERIC_BODY_{n}"));
        let turns: Vec<u32> = bodies
            .iter()
            .flatten()
            .filter_map(|&body| (1..=2).find(|&n| magazine(n) == body))
            .collect();
        assert!(turns.len() > 1, "{bodies:X?}");
        let canon: Vec<u32> = (0..turns.len() as u32).map(|n| n % 2 + 1).collect();
        assert_eq!(turns, canon);
    }

    fn career() -> Option<CareerMessages> {
        CareerMessages::from_globalb(&std::fs::read(GLOBALB).ok()?)
    }

    /// The tips (N77): 42 trigger 15 definitions, `ENGAGE_TIPS_AUDIO` to
    /// `ENGAGE_TIPS_ORGANIC`, each its own zone; 38 pay $25 and four $50
    /// (`+0xC`, `0x532D40`), $1,150 in all; one pops up by itself
    /// (`ENGAGE_TIP_CAREER_PROG`). Bayview's 56 tip zones: 42 hold one and
    /// the 14 others never show or send.
    #[test]
    fn the_tips_are_the_datas() {
        let Some(mut c) = career() else {
            return;
        };
        let tips: Vec<&crate::sms_data::MessageDef> =
            c.data.messages.iter().filter(|m| m.trigger == 15).collect();
        assert_eq!(tips.len(), 42);
        assert_eq!(tips[0].name, "ENGAGE_TIPS_AUDIO");
        assert_eq!(tips[41].name, "ENGAGE_TIPS_ORGANIC");
        let mut rewards = std::collections::BTreeMap::<u32, usize>::new();
        for tip in &tips {
            *rewards.entry(tip.parameters[1]).or_default() += 1;
        }
        assert_eq!(
            rewards.into_iter().collect::<Vec<_>>(),
            vec![(25, 38), (50, 4)]
        );
        let popups: Vec<&str> = tips
            .iter()
            .filter(|t| t.automatic_popup != 0)
            .map(|t| t.name.as_str())
            .collect();
        assert_eq!(popups, vec!["ENGAGE_TIP_CAREER_PROG"]);
        let Ok(paths) = std::fs::read("../nfsu2/TRACKS/ROUTESL4RA/PathsFreeRoam.bin") else {
            return;
        };
        let zones: Vec<u32> = crate::shops::parse_zones(&paths)
            .iter()
            .filter(|z| z.kind == 18)
            .map(|z| z.name_hash)
            .collect();
        assert_eq!(zones.len(), 56);
        let waiting = zones.iter().filter(|&&z| c.tip_waiting(z)).count();
        assert_eq!(waiting, 42);
        assert!(tips.iter().all(|t| zones.contains(&t.parameters[0])));
        // Each pays once: sent, its reward, then retained and its sign gone.
        let zone = tips[0].parameters[0];
        let sent = c.zone_entered(Some(zone)).unwrap();
        assert_eq!(c.reward(sent), 25);
        assert!(!c.tip_waiting(zone));
        assert_eq!(c.zone_entered(Some(zone)), None);
    }

    fn none(_: u32) -> StageCounts {
        StageCounts::default()
    }

    /// The first night's instruction (`0x533890`): delivered once, then
    /// retained; an unknown name delivers nothing.
    #[test]
    fn a_message_is_delivered_by_its_name_once() {
        let Some(mut c) = career() else {
            return;
        };
        let hash = crate::career::bstring_hash("SMS_INSTRUCTION");
        let at = c.deliver_named(hash).unwrap();
        assert_eq!(
            c.data.messages[c.messages.entries[at].definition].name,
            "SMS_INSTRUCTION"
        );
        assert_eq!(c.messages.notification, 1);
        assert!(c.deliver_named(hash).is_none());
        assert!(c.deliver_named(0x1234_5678).is_none());
        assert_eq!(c.unread(), 1);
    }

    #[test]
    fn a_result_a_race_and_a_zone_send_their_messages() {
        let Some(mut c) = career() else {
            return;
        };
        // A win sends the trigger 5 message, once; a loss the trigger 6.
        let won = c.race_result(true);
        assert_eq!(won.len(), 1);
        assert_eq!(c.data.messages[won[0]].trigger, 5);
        assert!(c.race_result(true).is_empty());
        let lost = c.race_result(false);
        assert_eq!(c.data.messages[lost[0]].trigger, 6);
        assert!(c.flashing());
        assert_eq!(c.unread(), 2);
        // A race by its hash: the one trigger 1 message names two.
        let race = c.data.messages.iter().find(|m| m.trigger == 1).unwrap();
        let hash = race.parameters[0];
        let sent = c.race_complete(hash, &none);
        assert_eq!(sent.len(), 1);
        // Count-triggered messages wait for the career's progress.
        assert!(c
            .data
            .messages
            .iter()
            .filter(|m| matches!(m.trigger, 9 | 10 | 12))
            .all(|m| m.parameters[0] & 0xFFFF != 0));
        // A zone, once: retained, the last zone left at the reset's 0.
        let zone = c.data.messages.iter().find(|m| m.trigger == 15).unwrap();
        let hash = zone.parameters[0];
        assert!(c.zone_entered(Some(hash)).is_some());
        assert_eq!(c.messages.last_zone, 0);
        assert!(c.zone_entered(Some(hash)).is_none());
        // An outrun's start, once.
        assert_eq!(c.outrun_start().len(), 1);
        assert!(c.outrun_start().is_empty());
    }

    /// `0x501370` reads the stage each count-triggered definition names
    /// (`p0 >> 16`), for triggers 10 and 12 as for 9 (`0x501400`,
    /// `0x501433`): stage 4's first win's unlock (`SMS_UNLOCK_30`, trigger
    /// 12, stage 4 at 1) waits however many stage 1 has won, as stage 3's
    /// first U.R.L. car (`SMS_CAR_UNLOCK_4`, trigger 10, stage 3 at 1).
    #[test]
    fn a_count_reads_the_stage_its_definition_names() {
        let Some(mut c) = career() else {
            return;
        };
        let index = |name: &str| c.data.messages.iter().position(|m| m.name == name).unwrap();
        let (unlock, car) = (index("SMS_UNLOCK_30"), index("SMS_CAR_UNLOCK_4"));
        // Stage 1 far on, stage 3 and 4 not begun.
        let early = |stage: u32| StageCounts {
            four: 0,
            ten: if stage == 1 { 10 } else { 0 },
            thirty_five: if stage == 1 { 20 } else { 0 },
        };
        let sent = c.race_complete(0, &early);
        assert!(!sent.contains(&unlock) && !sent.contains(&car), "{sent:?}");
        let later = |stage: u32| StageCounts {
            four: 0,
            ten: u32::from(stage == 3),
            thirty_five: u32::from(stage == 4),
        };
        let sent = c.race_complete(0, &later);
        assert!(sent.contains(&unlock) && sent.contains(&car), "{sent:?}");
    }

    /// The save keeps the messages, their read flags and the objective
    /// manager; a restore drops nothing the definitions still hold.
    #[test]
    fn the_save_round_trips_the_messages_and_the_objectives() {
        let Some(mut c) = career() else {
            return;
        };
        c.race_result(true);
        c.outrun_start();
        c.messages.read(0, 4);
        c.objectives.enqueue(4000, 14, 0x1234);
        c.objectives.raw[0x18] = 1;
        let mut save = SaveGame::default();
        c.store(&mut save);
        let text = crate::savegame::write(&save);
        let (back, refused) = crate::savegame::parse(&text);
        assert_eq!(refused, 0);
        let mut fresh = CareerMessages::new(c.data.clone());
        fresh.restore(&back);
        assert_eq!(fresh.messages, {
            let mut want = c.messages.clone();
            want.pending = want.pending_count();
            want
        });
        assert_eq!(fresh.objectives, c.objectives);
        assert_eq!(fresh.unread(), 1);
        // A save with no blobs leaves a fresh career as it is.
        let mut untouched = CareerMessages::new(c.data.clone());
        untouched.restore(&SaveGame::default());
        assert!(untouched.messages.entries.is_empty());
    }

    #[test]
    fn a_new_career_clears_the_messages_and_keeps_the_notification() {
        let Some(mut c) = career() else {
            return;
        };
        c.race_result(true);
        c.objectives.raw[2] = 0xAA;
        c.objectives.enqueue(1, 14, 1);
        c.new_career();
        assert!(c.messages.entries.is_empty());
        assert_eq!(c.messages.notification, 1);
        assert_eq!(c.objectives.raw[2], 0xAA);
        assert!(c.objectives.rows().iter().all(|r| r.kind == 0));
    }

    #[test]
    fn the_popup_waits_for_free_roam_and_shows_once() {
        let Some(mut c) = career() else {
            return;
        };
        // The automatic messages come on a trigger of their own: find one.
        let automatic = c
            .data
            .messages
            .iter()
            .position(|m| m.automatic_popup == 1)
            .unwrap();
        c.messages.append_plain(automatic);
        let gate = PopupGate {
            flow_present: true,
            flow: 4,
            world: 6,
            transition_a: 0,
            transition_b: 0,
            mode: 1,
            race: 0,
        };
        let shut = PopupGate { race: 1, ..gate };
        assert!(!c.popup(&shut).emitted);
        assert!(c.flashing());
        assert!(c.popup(&gate).emitted);
        assert!(!c.flashing());
        assert!(!c.popup(&gate).emitted);
    }
}
