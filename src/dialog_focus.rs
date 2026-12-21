//! Who reads the pad while something is over the game (run 0364: moving to
//! a special event's Accept, LEFT, opened the World Map as well, twice).
//!
//! **The original's**: a screen over the game, an engage dialog, the SMS
//! screens or the status screen, puts the game flow in state 6
//! (`0x606730`, the flow table `0x80214C`; the driving state is 4,
//! `0x60B3A0`). The player's control state follows it every frame
//! (`0x5EA650` from `0x5EB390`): flow state 6 gives control state 1, for
//! which `0x605C70` registers no joy event at all. The driving states 2 to
//! 5 register the pause (`0xBD`), the camera (`0x7D`), Read SMS (`0xC2`),
//! the engage action (`0xBF`), the World Map (`0xC0`), the status screen
//! (`0xC1`), Look Back (`0x7E`), the gears and the rest. The joy dispatch
//! (`0x5809C0`) calls only the handlers registered (`0x579410`), so while
//! a screen is up only its own handler reads: `UI_EngageEventDialog`'s
//! `0x498F00` takes LEFT (`0x9120409E`), RIGHT (`0xB5971BF1`), Accept
//! (`0x0C407210`) and Back (`0x911AB364`), and nothing else, START
//! included; the shop door's (`0x499690`) and the race's (`0x499C00`)
//! the same, all three opened by `0x498D00` under flow command `0x11`.
//!
//! **The port's screens over the world**, found for run 0364:
//! - **Ahead of the driving branch** in `main.rs`'s pad chain, each taking
//!   the pad whole, so no driving action is read under them: the cheat
//!   box, Options > Controls and its binding capture, the replay, the
//!   post-race pages and their questions, the career's save question, the
//!   SMS screens (the mailbox, a message, the delete question), the status
//!   screen, and the photo shoot and its cover (the Mark kept, ours).
//! - **The pause and its pages** ([`Holder::Pause`]): the race prompt (its
//!   180 ms input-ready, `0x35F8620B`, as built), the World Map, a shop's
//!   pages and their questions (`shop_dialog`); read by the pause's own
//!   block in the driving branch.
//! - **A question over the world** ([`Holder::Question`]): an event's or a
//!   magazine's offer, the expired task's retry and a shop's door
//!   (`magazine_task::Ask`), read inside the driving branch. Until
//!   2026-12-12 the driving actions before and after it read the same
//!   press: in the PS2 layout LEFT the World Map, RIGHT Read SMS, TRIANGLE
//!   the camera and CIRCLE Look Back.
//!
//! [`Holder::reads`] is the rule the driving branch asks before each
//! driving action, and [`Holder::pauses`] before START.

use crate::pad_bindings::Action;

/// What holds the pad this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Holder {
    /// Nothing over the game: every driving action reads.
    Game,
    /// The pause and its pages.
    Pause,
    /// A question over the world (`magazine_task::Ask`).
    Question,
}

impl Holder {
    /// From the driving branch's state: the pause open, a question up. A
    /// question under the pause waits for it (the question's own read is
    /// `!pause_menu_open`'s).
    pub fn of(pause: bool, question: bool) -> Holder {
        if pause {
            Holder::Pause
        } else if question {
            Holder::Question
        } else {
            Holder::Game
        }
    }

    /// Whether a driving action reads: on the game alone, as the original
    /// registers none under a screen. The Mark (ours, the run log's) still
    /// drops over a question, as over the photo shoot: none of its chords
    /// is a question's button. The pause's pages read SQUARE.
    pub fn reads(self, action: Action) -> bool {
        match self {
            Holder::Game => true,
            Holder::Question => action == Action::Mark,
            Holder::Pause => false,
        }
    }

    /// Whether START opens or closes the pause: not over a question, whose
    /// handler has no START (`0x498F00`).
    pub fn pauses(self) -> bool {
        self != Holder::Question
    }

    /// Whether the car's own controls (the stick, the pedals, the
    /// handbrake, the hydraulics and Look Back) read.
    pub fn drives(self) -> bool {
        self == Holder::Game
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pad_bindings::{
        Bindings, Chord, Input, MenuAction, PadState, Scheme, Taps, CTRL_LEFT,
    };

    fn pad(inputs: &[Input]) -> PadState {
        let mut state = PadState::default();
        for &input in inputs {
            match input {
                Input::FrontTouch => state.front_touch = true,
                other => match other.rear_zone() {
                    Some(zone) => state.rear[zone] = true,
                    None => state.buttons |= other.mask().unwrap_or(0),
                },
            }
        }
        state
    }

    /// The inputs a chord needs down.
    fn inputs(chord: Chord) -> Vec<Input> {
        chord.shift.into_iter().chain([chord.input]).collect()
    }

    /// The question's buttons: LEFT, RIGHT, Accept and Back as the menus
    /// bind them (`0x498F00`).
    const QUESTION: [MenuAction; 5] = [
        MenuAction::Left,
        MenuAction::Right,
        MenuAction::Accept,
        MenuAction::Back,
        MenuAction::BackToo,
    ];

    /// The PS2 layout and the buttons before it; each with the drag's
    /// scheme beside driving's.
    fn layouts() -> Vec<(&'static str, Bindings)> {
        vec![("ps2", Bindings::default()), ("legacy", Bindings::legacy())]
    }

    /// Run 0364: LEFT over the special event's offer is the World Map's
    /// button in the PS2 layout and the question's Accept; only the
    /// question reads it.
    #[test]
    fn run_0364s_left_moves_the_question_alone() {
        let bindings = Bindings::default();
        let (left, before, taps) = (pad(&[Input::Left]), PadState::default(), Taps::default());
        assert!(bindings.pressed(Scheme::Driving, Action::WorldMap, &left, &before, &taps));
        assert_eq!(
            bindings.pressed_menu(&left, &before, &taps) & CTRL_LEFT,
            CTRL_LEFT
        );
        let holder = Holder::of(false, true);
        assert_eq!(holder, Holder::Question);
        assert!(!holder.reads(Action::WorldMap));
        assert!(!holder.pauses());
        assert!(!holder.drives());
    }

    /// Over a question no driving action that a question's button presses
    /// reads, in either layout and either scheme; the Mark, the one
    /// left, is on none of them. Over the pause none reads; on the game
    /// all do.
    #[test]
    fn no_driving_action_shares_a_questions_button() {
        for (name, bindings) in layouts() {
            for scheme in [Scheme::Driving, Scheme::Drag] {
                for menu in QUESTION {
                    let press = pad(&inputs(bindings.menu_chord(menu)));
                    let (before, taps) = (PadState::default(), Taps::default());
                    assert_ne!(bindings.pressed_menu(&press, &before, &taps), 0, "{name}");
                    for action in Action::ALL {
                        let fires = bindings.pressed(scheme, action, &press, &before, &taps)
                            || bindings.held(scheme, action, &press);
                        if fires {
                            assert!(
                                !Holder::Question.reads(action),
                                "{name} {scheme:?} {menu:?} {action:?}"
                            );
                        }
                    }
                }
            }
            for action in Action::ALL {
                assert!(Holder::Game.reads(action));
                assert!(!Holder::Pause.reads(action));
                assert_eq!(Holder::Question.reads(action), action == Action::Mark);
            }
        }
    }

    /// START: the pause opens on the game and closes from its pages, and a
    /// question holds it. The car drives on the game alone.
    #[test]
    fn start_and_the_car_wait_for_a_question() {
        assert!(Holder::of(false, false).pauses());
        assert!(Holder::of(true, false).pauses());
        assert!(Holder::of(true, true).pauses());
        assert!(!Holder::of(false, true).pauses());
        assert!(Holder::Game.drives());
        assert!(!Holder::Pause.drives());
        assert!(!Holder::Question.drives());
    }
}
