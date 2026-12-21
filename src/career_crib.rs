//! The crib (item 70, research note N52,
//! `tools/research-next/n52_crib_spec.json`; `0x495A30`, `0x537980`,
//! `0x5377A0`, `0x4DF3A0`, `0x4AF820`, `0x4AF630` to `0x4AF819`): where a
//! career starts once D-Day is over, and its screen.
//!
//! - **The entry** (`0x495A30`): with `DDAY_EVENT_B` done (`0x500B80`) the
//!   career's start sets the session (`0x850078` 1, `0x836324` 1) and
//!   replaces `UI_StartCareer.fng` with `UI_CareerCrib.fng` (`0x537980`),
//!   before any opening movie or world start (`career_dday::entry`'s
//!   `Route::Crib`).
//! - **The rows** (`0x4AF820`), in order: Return to Explore Mode, World Map
//!   (only past stage 1: the career's stage `0x862838` signed over 1), Car
//!   Select, Change Parts, Performance Tuning / Dyno, View Rewards, Save,
//!   Back to Main Menu; each an icon and a label (`0x51F670`), its action
//!   the row's vtable `+4`, which answers only the accept message
//!   `0x0C407210`.
//! - **The actions**: Return to Explore Mode asks `CONFIRM_RESUME_EXPLORE`
//!   ("Return to Explore Mode?"); Back to Main Menu asks `0xCB5E3178` ("Are
//!   you sure you want to quit to the main menu?"), both in
//!   `GenericDialog_SMALL.fng`; Performance Tuning / Dyno asks
//!   `0xB10AE56F` ("Do you wish to Performance Tune / Dyno your car?") in
//!   `GenericDialog_Small.fng`, its buttons Yes (`0xF770`) and No
//!   (`0x61C`); each question dims the crib (`0x55DDA0(0x96DDA9E6)`). Car
//!   Select, View Rewards and World Map replace the crib with
//!   `UI_CareerCarSelect.fng`, `UI_CribRewardOptionsMain.fng` and
//!   `UI_CareerWorldMap.fng`; Change Parts opens the customisation in the
//!   career's garage (`0x552CC0(1, crib, 0, the car)`: `0x83898C` 1, whose
//!   access tests take only what the car owns, `shop_access::MODE_GARAGE`);
//!   Save the career's save (`0x5032C0`, then the prompt `0x4A3100`, N53's).

/// The crib's screen.
pub const PACKAGE: &str = "UI_CareerCrib.fng";
/// The message the rows' actions answer (`0x4AF630`'s test).
pub const ACCEPT: u32 = 0x0C40_7210;
/// The message a question's buttons dim the crib with (`0x55DDA0`).
pub const DIM: u32 = 0x96DD_A9E6;

/// A row of the crib.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    Resume,
    WorldMap,
    CarSelect,
    ChangeParts,
    Tuning,
    Rewards,
    Save,
    MainMenu,
}

/// A question a row asks (`0x558790`): its body, its two buttons' labels
/// and messages, and the message BACK sends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Question {
    pub package: Option<&'static str>,
    pub body: u32,
    pub first: (u32, u32),
    pub second: (u32, u32),
    pub back: u32,
}

/// What a row's action does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Ask(Question),
    /// The crib replaced by another screen (`0x537980`).
    Replace(&'static str),
    /// `0x552CC0(1, ...)`: the customisation in the career's garage.
    ChangeParts,
    /// `0x5032C0`, `0x4A3100`.
    Save,
}

/// `CONFIRM_RESUME_EXPLORE`.
pub const CONFIRM_RESUME: u32 = 0x60B4_2AFB;
/// "Are you sure you want to quit to the main menu?"
pub const CONFIRM_QUIT: u32 = 0xCB5E_3178;
/// "Do you wish to Performance Tune / Dyno your car?"
pub const CONFIRM_TUNING: u32 = 0xB10A_E56F;

impl Row {
    pub const ALL: [Row; 8] = [
        Row::Resume,
        Row::WorldMap,
        Row::CarSelect,
        Row::ChangeParts,
        Row::Tuning,
        Row::Rewards,
        Row::Save,
        Row::MainMenu,
    ];

    /// The icon's texture (`0x51F670`'s first argument is its hash).
    pub fn icon(self) -> &'static str {
        match self {
            Row::Resume => "CRIB_ICON_RESUME_CAREER",
            Row::WorldMap => "CRIB_ICON_WORLD_MAP",
            Row::CarSelect => "CRIB_ICON_CAR_SELECT",
            Row::ChangeParts => "CRIB_ICON_CHANGE_PARTS",
            Row::Tuning => "CRIB_ICON_TEST_TRACK",
            Row::Rewards => "CRIB_ICON_REWARDS",
            Row::Save => "CRIB_ICON_SAVE_LOAD",
            Row::MainMenu => "CRIB_ICON_MAIN_MENU",
        }
    }

    /// The label's language hash, pushed to the icon option (`0x51F670`)
    /// in `0x4AF820`: drawn on `ICON_TITLE` by its hash, the package's own
    /// where a file lacks it.
    pub fn label(self) -> u32 {
        match self {
            Row::Resume => 0x194E_FA7A,
            Row::WorldMap => 0x9C07_CA52,
            Row::CarSelect => 0x4518_79E2,
            Row::ChangeParts => 0xABB2_4BBC,
            Row::Tuning => 0x8513_F2C0,
            Row::Rewards => 0xCE62_C0BF,
            Row::Save => 0x03EC_7395,
            Row::MainMenu => 0x046E_7D84,
        }
    }

    /// The row's vtable and action (`+4`).
    pub fn vtable(self) -> (u32, u32) {
        match self {
            Row::Resume => (0x0079_0CF4, 0x004A_F630),
            Row::WorldMap => (0x0079_0D44, 0x004A_F710),
            Row::CarSelect => (0x0079_0D04, 0x004A_F6B0),
            Row::ChangeParts => (0x0079_0CFC, 0x004A_F680),
            Row::Tuning => (0x0079_0D6C, 0x004A_F780),
            Row::Rewards => (0x0079_0D24, 0x004A_F6E0),
            Row::Save => (0x0079_0D64, 0x004A_F740),
            Row::MainMenu => (0x0079_0D8C, 0x004A_F7D0),
        }
    }

    /// Byte `+0x45` of the row (`0x4AF820`): set on the rows that ask.
    pub fn byte45(self) -> bool {
        matches!(self, Row::Resume | Row::Tuning | Row::MainMenu)
    }

    /// `0x4AF630` to `0x4AF819`: what accepting the row does; nothing for
    /// any other message.
    pub fn action(self, message: u32) -> Option<Action> {
        if message != ACCEPT {
            return None;
        }
        Some(match self {
            // `GenericDialog_SMALL.fng` (`0x4AF65F`, `0x4AF7FF`).
            Row::Resume => Action::Ask(Question {
                package: Some("GenericDialog_SMALL.fng"),
                body: CONFIRM_RESUME,
                first: (0x8857_9775, 0x451E_768E),
                second: (0xBE50_3981, 0x43DA_9FD0),
                back: 0x43DA_9FD0,
            }),
            Row::MainMenu => Action::Ask(Question {
                package: Some("GenericDialog_SMALL.fng"),
                body: CONFIRM_QUIT,
                first: (0x8857_9775, 0x30ED_2368),
                second: (0xBE50_3981, 0x43DA_9FD0),
                back: 0x43DA_9FD0,
            }),
            Row::Tuning => Action::Ask(Question {
                package: Some("GenericDialog_Small.fng"),
                body: CONFIRM_TUNING,
                first: (0xF770, 0x34DC_1BEC),
                second: (0x61C, 0x1FAB_5998),
                back: 0x1FAB_5998,
            }),
            Row::CarSelect => Action::Replace("UI_CareerCarSelect.fng"),
            Row::Rewards => Action::Replace("UI_CribRewardOptionsMain.fng"),
            Row::WorldMap => Action::Replace("UI_CareerWorldMap.fng"),
            Row::ChangeParts => Action::ChangeParts,
            Row::Save => Action::Save,
        })
    }
}

/// The crib's World Map (`UI_CareerWorldMap.fng`, `0x4E0F60`): Accept
/// (`0x0C407210` or `0x406415E3`) on an event asks
/// `UI_CAREER_CRIB_RUN_RACE` ("Would you like to race this event?",
/// `0x558790` in the default dialog), Yes (`0xF770`) sending `0x51123592`,
/// No (`0x61C`) and BACK `0xB4623F67`. Yes fades the screen out and, at
/// the fade's end (`0xC98356BA`), saves (`0x5032C0`), counts the race
/// entered (`0x541160`) and starts it (`0x5325E0`).
pub const RUN_RACE: Question = Question {
    package: None,
    body: 0xEC94_88BB,
    first: (0xF770, 0x5112_3592),
    second: (0x61C, 0xB462_3F67),
    back: 0xB462_3F67,
};

/// The crib map's Accept messages (`0x4E0F60`).
pub const MAP_ACCEPT: [u32; 2] = [ACCEPT, 0x4064_15E3];

/// The crib map's answer to `message` on its selection: an event's
/// question, or nothing (the region's own row, `0x51F7E0` 1, or no event;
/// any other message).
pub fn map_accept(message: u32, event: Option<usize>) -> Option<(Question, usize)> {
    MAP_ACCEPT
        .contains(&message)
        .then_some(event)
        .flatten()
        .map(|event| (RUN_RACE, event))
}

/// `0x4AF820`: the rows at the career's stage.
pub fn rows(stage: i32) -> Vec<Row> {
    Row::ALL
        .into_iter()
        .filter(|&row| row != Row::WorldMap || stage > 1)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The replaced screens are the executable's strings (`0x790D0C`,
    /// `0x78F5D4`, `0x790D4C`), as the packet's services name their
    /// addresses.
    #[test]
    fn the_rows_replace_the_crib_with_the_originals_screens() {
        assert_eq!(
            Row::CarSelect.action(ACCEPT),
            Some(Action::Replace("UI_CareerCarSelect.fng"))
        );
        assert_eq!(rows(1).len(), 7);
        assert_eq!(rows(2).len(), 8);
        assert_eq!(rows(-1)[1], Row::CarSelect);
    }

    /// The crib map's question (`0x4E0F60`): its body the label's hash,
    /// asked only on Accept's two messages and only for an event.
    #[test]
    fn the_crib_map_asks_to_race_an_event() {
        assert_eq!(
            crate::car_parts_db::bstring_hash("UI_CAREER_CRIB_RUN_RACE"),
            RUN_RACE.body
        );
        assert_eq!(map_accept(ACCEPT, Some(4)), Some((RUN_RACE, 4)));
        assert_eq!(map_accept(0x4064_15E3, Some(0)), Some((RUN_RACE, 0)));
        assert_eq!(map_accept(ACCEPT, None), None);
        assert_eq!(map_accept(0x911A_B364, Some(4)), None);
    }
}
