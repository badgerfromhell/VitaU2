//! Which movie plays when (item 170; research note N15a, `n15_triggers_spec.json`):
//! the movie queue and what each of its modes does at the end.
//!
//! - **The queue** (`0x53D630`, `0x53D710`, `0x53D7A0`, `0x557DF0`): four
//!   name slots of 64 bytes, the current one and a mode. A race's intro is
//!   mode 1, a shop's first visit mode 2, a race's outro mode 4, the
//!   career's opening mode 6. Scene20 brings DriftTut after it (mode 1),
//!   Scene07 brings UpperClass (mode 4); no queue holds more than two.
//! - **The intro** (`0x499B50`): with the race active and its event's intro
//!   (the name pool at `+0x02`) not empty, the queue; else the race starts.
//! - **The outro** (`0x513A50`, after `0x54C9D0`): none after a race started
//!   from the crib's World Map (`+0xD27`, `career_race::plays_outro`); the
//!   event's outro (`+0x04`) when it was won; else Scene07 when
//!   the stage has just become 2; else, for the event `0x04CCE3E1`, Scene15
//!   won and Scene16 lost; else none, and the world comes back (code 11).
//! - **A shop** (`0x500460`, `0x4995A0`): its row's movie (`+0x20`) unless
//!   its first matching progress is complete (`6 == 5`). Two rows have one:
//!   `CC_CAR_LOT_1` Scene05 and `CRIB_1` Scene06.
//! - **The opening** (`0x53D710`): `scene01` until the flag `0x86347C` is
//!   set; its end sets it and completes the event `0xDD60E402`, or
//!   `0xDD60E403` once that one is done.
//! - **Advance** (`0x55AFE0`): the movie's completion (`0xC3960EB9`) always
//!   moves to the next slot; Accept (`0x406415E3`) or Start (`0xB5AF2461`)
//!   only once the screen's timer is past half a second. An empty next slot
//!   ends the queue (`0x8383A8`).
//! - **The end** (`0x54AF80`, its table `0x54AFE8`): mode 1 starts the race
//!   (`0x499B10`), 2 returns from the shop (`0x499560`), 4 brings back the
//!   world (`0x5F41E0(11, 0)`), 6 resolves the opening; 3 and 5 nothing.
//! - **The file** (`0x51C740`, `0x566240`): `MOVIES\` name `.vp6`, found
//!   regardless of case; a missing one sends the completion at once, with
//!   no `blank` in its place.

/// The queue's slots (`0x8382A0`).
pub const SLOTS: usize = 4;
/// A slot's name, its terminating zero included.
pub const NAME_BYTES: usize = 64;

/// The movie screen's events (`0x55AFE0`).
pub const COMPLETION: u32 = 0xC396_0EB9;
pub const ACCEPT: u32 = 0x4064_15E3;
/// PAD_START, `0x54D4B0`'s bit 6 (`0x7F7D38`); PAD_BACK (`0x911AB364`)
/// does not skip.
pub const START: u32 = 0xB5AF_2461;

/// The career opening's two events (`0x500B80`).
pub const OPENING: u32 = 0xDD60_E402;
pub const OPENING_DONE: u32 = 0xDD60_E403;
/// The event whose outro is Scene15 or Scene16.
pub const SCENE15_EVENT: u32 = 0x04CC_E3E1;

/// A queue's mode (`0x838568`).
pub mod mode {
    pub const RACE_INTRO: u8 = 1;
    pub const SHOP: u8 = 2;
    pub const OUTRO: u8 = 4;
    pub const OPENING: u8 = 6;
}

/// The movie queue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Queue {
    pub mode: u8,
    pub current: usize,
    pub slots: [String; SLOTS],
}

impl Queue {
    /// A queue of `name` in `mode`, with the movie its mode brings after it.
    pub fn new(mode: u8, name: &str) -> Self {
        let mut names = vec![name];
        if mode == mode::RACE_INTRO && name.eq_ignore_ascii_case("Scene20") {
            names.push("DriftTut");
        }
        if mode == mode::OUTRO && name.eq_ignore_ascii_case("Scene07") {
            names.push("UpperClass");
        }
        let mut slots: [String; SLOTS] = Default::default();
        for (slot, name) in slots.iter_mut().zip(names) {
            *slot = name.chars().take(NAME_BYTES - 1).collect();
        }
        Self {
            mode,
            current: 0,
            slots,
        }
    }

    /// The movie playing.
    pub fn playing(&self) -> &str {
        self.slots.get(self.current).map_or("", String::as_str)
    }

    /// `0x55AFE0`: the screen's `event` with its timer at `timer`.
    pub fn advance(&mut self, event: u32, timer: f32) -> Advance {
        let admitted = event == COMPLETION
            || ((event == ACCEPT || event == START) && crate::movie_player::skip_allowed(timer));
        if !admitted {
            return Advance::Refused;
        }
        self.current += 1;
        match self.slots.get(self.current) {
            Some(next) if !next.is_empty() => Advance::Next(next.clone()),
            _ => Advance::Finished,
        }
    }
}

/// What an event did to the queue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Advance {
    /// A skip before half a second: nothing.
    Refused,
    /// The next movie, to load and play (`0x537490`).
    Next(String),
    /// The queue is done: its mode's end follows.
    Finished,
}

/// `0x54AF80`: what a finished queue's mode does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Finish {
    /// `0x499B10`.
    RaceStart,
    /// `0x499560`.
    ShopReturn,
    /// `0x5F41E0(11, 0)`.
    World,
    /// `0x4FFC90`, `0x5410E0`, `0x5404A0`: the flag `0x86347C` set and the
    /// event completed.
    Opening {
        event: u32,
    },
    Nothing,
}

/// The end of a queue in `mode`; `opening_completed` whether `0xDD60E402`
/// was already complete.
pub fn finish(mode: u8, opening_completed: bool) -> Finish {
    match mode {
        mode::RACE_INTRO => Finish::RaceStart,
        mode::SHOP => Finish::ShopReturn,
        mode::OUTRO => Finish::World,
        mode::OPENING => Finish::Opening {
            event: if opening_completed {
                OPENING_DONE
            } else {
                OPENING
            },
        },
        _ => Finish::Nothing,
    }
}

/// `0x499B50`: a race's intro queue, when the race is active and its event
/// has one.
pub fn race_intro(intro: &str, active: bool) -> Option<Queue> {
    (active && !intro.is_empty()).then(|| Queue::new(mode::RACE_INTRO, intro))
}

/// A career race's intro at its start: [`race_intro`] at a round's first,
/// none at a U.R.L. tournament's later rounds. The queue's only maker
/// (`0x53D630`) has one caller, `0x499B50`, the event's engage dialog's
/// Accept (`0x499C00`); Next Race (`0x4BEC90`) moves the round on
/// (`0x54CAE0` -> `0x541580`) and restarts the race at state 10
/// (`0x5F41E0(10, 0)`), not through the dialog, so the original plays
/// `S3_URL_4`'s Scene18, `S3_URL_6`'s Scene09, `S4_URL_4`'s Scene10,
/// `S5_URL_4`'s Scene11 and `S5_URL_8`'s Scene13 once, before round one.
/// Until 2026-12-11 the port's Next Race, a start of its own, played the
/// intro again before every round. `active`: started through that dialog;
/// the crib's map (`0x4E1279`) and the debug start are not, and play none.
pub fn round_intro(intro: &str, active: bool, round: usize) -> Option<Queue> {
    race_intro(intro, active && round == 0)
}

/// A career race's outro after its post, as `0x54C9D0` asks `0x513A50`:
/// the event's authored stage (`+0x37`, read before the post) against the
/// career's stage after it (`+0x7AF8`, the post's gate having moved it),
/// the changed flag their difference and the stage the career's. Until
/// 2026-12-11 the port passed the event's stage and no change, so stage 1's
/// last race won never played Scene07 and UpperClass.
pub fn post_outro(
    outro: &str,
    event_hash: u32,
    completed: bool,
    from_map: bool,
    event_stage: i32,
    career_stage: i32,
) -> Option<Queue> {
    race_outro(
        outro,
        event_hash,
        completed,
        from_map,
        event_stage != career_stage,
        career_stage,
    )
}

/// `0x513A50`: a finished race's outro, if any; `from_map` a race started
/// from the crib's World Map (`+0xD27`, the fixtures' `replay_D27`).
pub fn race_outro(
    outro: &str,
    event_hash: u32,
    completed: bool,
    from_map: bool,
    stage_changed: bool,
    stage: i32,
) -> Option<Queue> {
    if from_map {
        return None;
    }
    let name = if !outro.is_empty() && completed {
        outro
    } else if stage_changed && stage == 2 {
        "Scene07"
    } else if event_hash == SCENE15_EVENT {
        if completed {
            "Scene15"
        } else {
            "Scene16"
        }
    } else {
        return None;
    };
    Some(Queue::new(mode::OUTRO, name))
}

/// `0x500460`: a shop's first-visit movie, unless its first matching
/// progress is complete (`progress == 5`).
pub fn shop_movie(movie: &str, progress: Option<u8>) -> Option<Queue> {
    (!movie.is_empty() && progress != Some(5)).then(|| Queue::new(mode::SHOP, movie))
}

/// `0x53D710`: the career's opening, until its flag is set.
pub fn career_opening(opened: bool) -> Option<Queue> {
    (!opened).then(|| Queue::new(mode::OPENING, "scene01"))
}

/// A shop row's movie (`+0x20`, 32 bytes) out of GLOBALB's shop chunk.
pub fn shop_row_movie(row: &[u8]) -> String {
    let field = row.get(0x20..0x40).unwrap_or_default();
    let end = field.iter().position(|&b| b == 0).unwrap_or(field.len());
    String::from_utf8_lossy(&field[..end]).into_owned()
}

/// `0x51C740`: the movie's file in `dir`, whatever the case of its name;
/// `None` is the original's missing file.
pub fn movie_file(dir: &str, name: &str, files: &[String]) -> Option<String> {
    let wanted = format!("{name}.vp6");
    files
        .iter()
        .find(|file| file.eq_ignore_ascii_case(&wanted))
        .map(|file| format!("{dir}/{file}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::career::Catalogue;

    const GLOBALB: &str = "../nfsu2/GLOBAL/GLOBALB.BUN";

    /// The fourteen events with a movie and the two shops, by name.
    #[test]
    fn the_catalogue_names_its_movies() {
        let Ok(globalb) = std::fs::read(GLOBALB) else {
            return;
        };
        let catalogue = Catalogue::parse(&globalb).expect("catalogue");
        let with: Vec<(usize, &str, &str)> = catalogue
            .events
            .iter()
            .filter(|event| !event.intro_movie.is_empty() || !event.outro_movie.is_empty())
            .map(|event| {
                (
                    event.index,
                    event.intro_movie.as_str(),
                    event.outro_movie.as_str(),
                )
            })
            .collect();
        assert_eq!(with.len(), 14);
        assert!(with.contains(&(40, "SCENE20", "")), "{with:?}");
        assert!(with.contains(&(105, "SCENE11", "SCENE12")), "{with:?}");
        assert!(with.contains(&(209, "", "INDUSTEAST")), "{with:?}");
        let shops: Vec<(usize, &str)> = catalogue
            .shops
            .iter()
            .enumerate()
            .filter(|(_, shop)| !shop.movie.is_empty())
            .map(|(index, shop)| (index, shop.movie.as_str()))
            .collect();
        assert_eq!(shops, [(10, "SCENE05"), (18, "SCENE06")]);
    }
}
