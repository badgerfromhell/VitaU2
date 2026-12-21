//! The crib's World Map (item 70; `UI_CareerWorldMap.fng`, the research note
//! `tools/research-canonscreens/CRIB_MAP.md`; the factory `0x4F9D30`, the
//! constructor `0x4EE690`, the handler `0x4E0F60`): the crib's own screen,
//! which its World Map row opens in the crib's place (`career_crib`), not the
//! in-game World Map (`UI_InGame_WorldMap.fng`, `world_map`).
//!
//! - **The pages** (`0x4CBF80`): one for each stage from 1 whose gate has
//!   latched (`0x500C00(i)`, the block's `+0xFC`,
//!   [`crate::career_progress::Block::flag`]), stopping at the first that has
//!   not; its title `Stage %d` (`0x0A96B270`) on `0xC8E97C9C`. LEFT and
//!   RIGHT step them (`0x4E0E50`), not wrapping, each step's sound the
//!   scrollbar's Left or Right; a new page lists its rows from the first.
//! - **The rows** (`0x4E0CE0`, `0x4E0C30`, `0x4B1360`): first the stage's own
//!   row, whose map is the stage's view (`0x7F4388`) and whose panel is blank
//!   (`0x496EF0`; its comment, `UI_CRIB_REGION_%d_COMMENT`, goes to a fifth
//!   label the package does not have, so nothing shows); then, when the
//!   stage's gate has latched, every career event authored to it (page 1
//!   also stage 0's), in the catalogue's order, its first track in the track
//!   table (`0x5D3E40`), D-Day's two left out, 71 at most. Every row is a
//!   `U2_MINI_ICON` in the `EVENT_ICONS` column, won or not: the panel says
//!   which. UP and DOWN step them (`0x4CC140`), not wrapping, the
//!   scrollbar's Up and Down.
//! - **The panel** (`0x496D70`): Event Status, Completed or Not Completed
//!   (`0x500B80`); the Race Type (`0x496D10`); the Distance (the track's
//!   `+0x98`, `%$.2f %s`, as Quick Race's); and Best Time (sprints and
//!   drags), Best Lap (circuits and Street X) or Best Score (drifts): the
//!   profile's race records (`race_records`, `0x502AA0`, `0x502C50`), else
//!   the track's own (`+0x9C` or `+0xA0` in ms, `+0xA4` or `+0xA8` in
//!   points, by the slot's direction), which `GLOBALB.BUN` holds as 0 for
//!   every track.
//! - **Accept** (`0x0C407210`, `0x406415E3`): nothing on the stage's row;
//!   on an event the Select sound and the question
//!   [`crate::career_crib::RUN_RACE`]. **BACK**: the Back sound and the crib
//!   again (`UI_CareerCrib.fng`).
//! - **The map** (`0x4CDD40`, `0x498600`, `0x4B4B80`, `0x498630`): a row
//!   chosen stamps the clock (`+0x22C`; the screen's opening too), and 0.3 s
//!   on its track's map, `TRACKS/TRACKMAP<id>.bin`, is asked for; until it is
//!   bound the last one stands, and the image is hidden until the first. Once
//!   bound: a view of size 0 shows the whole map; an instant one its crop at
//!   once; any other the whole map for 0.5 s, then over 0.5 s the crop,
//!   eased by `sin(t π/2)` (`0x43C350`), the UV `[x f, y f, x f + s, y f + s]
//!   / 512` with `s = 512 - (512 - size) f`.
//! - **The help bar** (`0x54E6E0`): the package's mask, `0x8401`, and Select
//!   Event (`0x2000000`) while the row is an event's.
//!
//! The column's slots slide as the parts browser's (`feng::mini_column`), in
//! the window the constructor sets the scroller (273, `+0x50`) at 20 apart
//! (`+0x5C`), the selection at `MINI_MASTER`. A tap (item 197) on the
//! selected icon presses it, as the PC's click on `MINI_MASTER` does
//! (`0x9803F6E2`); on another it walks the selection there (ours: the PC's
//! mouse steps them by the scrollbar); the arrows step as their keys.

use crate::career::Catalogue;
use crate::fe_sounds::{Action, Control};
use crate::feng::{self, Changes, Package};
use crate::race_records::Records;

/// The screen's package (`FrontB.lzc`).
pub const PACKAGE: &str = "UI_CareerWorldMap.fng";
/// Every row's icon, `U2_MINI_ICON` (`0x4E0CE0`, `0x505450`).
pub const ICON: u32 = 0x0B11_4ADA;
/// The help bar's Select Event, added while the row is an event's
/// (`0x4CC140`, `0x4E0E50`).
pub const SELECT_EVENT: u32 = 0x200_0000;

/// The package's objects by hash.
pub mod object {
    /// The page's title, `Stage %d`.
    pub const STAGE: u32 = 0xC8E9_7C9C;
    /// `SCROLLBAR_ARROW_1` and `_2`, the pages' (`+0x50`, `+0x54`).
    pub const PAGE_LEFT: u32 = 0x4449_69FD;
    pub const PAGE_RIGHT: u32 = 0x4449_69FE;
    /// `SideScrollBar_Arrow_1` and `_2`, the rows' (`+0x5C`, `+0x58`).
    pub const ROW_UP: u32 = 0x640F_0F22;
    pub const ROW_DOWN: u32 = 0x640F_0F23;
    /// `SideScrollBar_Handle`, down `SideScrollBar_Backing`.
    pub const HANDLE: u32 = 0xF31E_8ED3;
    pub const BACKING: &str = "SideScrollBar_Backing";
    /// The map's image (`+0x1F8`), hidden until a map is bound.
    pub const MAP: u32 = 0x90FE_80F3;
    /// The panel's labels and values, four of the five the code fills
    /// (`0x4D2F5C61 + n`, `0x23EAE8B9 + n`); the fifth of each is absent.
    pub const LABELS: [u32; 4] = [0x4D2F_5C61, 0x4D2F_5C62, 0x4D2F_5C63, 0x4D2F_5C64];
    pub const VALUES: [u32; 4] = [0x23EA_E8B9, 0x23EA_E8BA, 0x23EA_E8BB, 0x23EA_E8BC];
    /// The column's slots, the template and the selection's pulse.
    pub const ICONS: &str = "EVENT_ICONS";
    pub const MASTER: &str = "MINI_MASTER";
    pub const HIGHLIGHT: &str = "U2_MINI_ICON_HIGHLIGHT";
}

/// The language's strings the screen prints (`English.bin`).
pub mod string {
    pub const STAGE: u32 = 0x0A96_B270;
    pub const EVENT_STATUS: u32 = 0xED8C_A191;
    pub const COMPLETED: u32 = 0xB1EE_4CA9;
    pub const NOT_COMPLETED: u32 = 0xD11E_CD79;
    pub const RACE_TYPE: u32 = 0x7F90_4AE8;
    pub const DISTANCE: u32 = 0x7019_ADD7;
    pub const BEST_SCORE: u32 = 0x4E0A_36A0;
    pub const BEST_TIME: u32 = 0xDB0C_5EFD;
    pub const BEST_LAP: u32 = 0x3B4A_1ECB;
}

/// The distance's words, `UI_MILES_ABBR` and `UI_KILOMETERS_ABBR`
/// (`0x496E1A`: the second, plus `0xF6640E9B` in miles).
pub const MILES: u32 = 0xAC3A_4F4C;
pub const KILOMETRES: u32 = 0xB5D6_40B1;

/// The scroller's window, all of it (`0x4EE690` sets `+0x50` 273).
pub const WINDOW: f32 = 273.0;
/// Between two slots (`+0x5C`, 20).
pub const SPACING: f32 = 20.0;
/// The map is asked for once the selection has stood this long (`+0x22C`).
pub const MAP_WAIT: f32 = 0.3;
/// The zoom's timer (`0x4B4B80(0.5 + 0.5)`, 4000 ticks) and its second
/// half, the move.
pub const ZOOM_SECONDS: f32 = 1.0;
pub const ZOOM_MOVE: f32 = 0.5;
/// A map's side in texels (`0x78A18C`).
const MAP_SIDE: f32 = 512.0;
/// The events a page lists at most (`0x4B1360` stops past 0x46).
pub const MAX_EVENTS: usize = 71;
/// D-Day's two events, never listed.
pub const DDAY: [u32; 2] = [0xDD60_E402, 0xDD60_E403];

/// A map and the crop it zooms to.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct View {
    pub x: f32,
    pub y: f32,
    pub size: f32,
    /// `TRACKMAP<track>`; 0 none.
    pub track: i32,
    /// The crop at once, without the zoom.
    pub instant: bool,
}

impl View {
    const fn stage(x: f32, y: f32, size: f32, track: i32) -> View {
        View {
            x,
            y,
            size,
            track,
            instant: false,
        }
    }

    /// `0x498630(t)`: the UV at `t` of the zoom, 0 the whole map, 1 the crop.
    pub fn uv(&self, t: f32) -> [f32; 4] {
        let f = (t * std::f32::consts::FRAC_PI_2).sin();
        let side = MAP_SIDE - (MAP_SIDE - self.size) * f;
        let (x, y) = (self.x * f, self.y * f);
        [
            x / MAP_SIDE,
            y / MAP_SIDE,
            (x + side) / MAP_SIDE,
            (y + side) / MAP_SIDE,
        ]
    }
}

/// The stages' own views (`0x7F4388`, 20 bytes each): their maps, the
/// region's whole, 4500 to 4504; 6 and 7 none.
pub const STAGE_VIEWS: [View; 8] = [
    View::stage(0.0, 0.0, 512.0, 4000),
    View::stage(163.0, 154.0, 350.0, 4500),
    View::stage(126.0, 93.0, 387.0, 4501),
    View::stage(17.0, 5.0, 480.0, 4502),
    View::stage(0.0, 0.0, 512.0, 4503),
    View::stage(0.0, 0.0, 512.0, 4504),
    View::stage(0.0, 0.0, 0.0, 0),
    View::stage(0.0, 0.0, 0.0, 0),
];

/// What the screen reads of a track record (`GLOBALB.BUN`'s `0x34201`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrackRecord {
    /// `+0x8A`.
    pub id: i16,
    /// `+0x98`, metres.
    pub length: i32,
    /// `+0x9C`, `+0xA0`: the default best times, ms, forward and backward.
    pub times: [f32; 2],
    /// `+0xA4`, `+0xA8`: the default best scores.
    pub scores: [i32; 2],
    /// `+0x118` to `+0x124`: its map's crop.
    pub view: View,
}

const TRACK_CHUNK: u32 = 0x0003_4201;
const TRACK_BYTES: usize = 0x128;

fn word(bytes: &[u8], at: usize) -> Option<[u8; 4]> {
    bytes.get(at..at + 4)?.try_into().ok()
}

/// Every track record, in order.
pub fn track_records(globalb: &[u8]) -> Vec<TrackRecord> {
    let mut at = 0usize;
    while let (Some(id), Some(size)) = (word(globalb, at), word(globalb, at + 4)) {
        let payload = at + 8;
        let next = payload.saturating_add(u32::from_le_bytes(size) as usize);
        if next > globalb.len() {
            break;
        }
        if u32::from_le_bytes(id) == TRACK_CHUNK {
            return globalb[payload..next]
                .chunks_exact(TRACK_BYTES)
                .filter_map(|r| {
                    let f = |at| word(r, at).map(f32::from_le_bytes);
                    let i = |at| word(r, at).map(i32::from_le_bytes);
                    let id = i16::from_le_bytes([r[0x8A], r[0x8B]]);
                    Some(TrackRecord {
                        id,
                        length: i(0x98)?,
                        times: [f(0x9C)?, f(0xA0)?],
                        scores: [i(0xA4)?, i(0xA8)?],
                        view: View {
                            x: f(0x118)?,
                            y: f(0x11C)?,
                            size: f(0x120)?,
                            track: i32::from(id),
                            instant: r[0x124] != 0,
                        },
                    })
                })
                .collect();
        }
        at = next;
    }
    Vec::new()
}

/// A row's best: a time in the race clock's ticks, or a drift's points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Best {
    Ticks(i64),
    Score(i32),
}

/// An event's row (`0x4B1200`, 0x38 bytes).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EventRow {
    /// Its index in the catalogue.
    pub event: usize,
    pub hash: u32,
    /// `+0x04`: circuit 0, sprint 1, Street X 2, drag 4, drift 5.
    pub race_type: u8,
    /// `+0x1C`.
    pub track: i16,
    /// `+0x20`: done (`0x500B80`).
    pub done: bool,
    /// `+0x14`: metres.
    pub length: i32,
    /// `+0x08` or `+0x0C`.
    pub best: Best,
    pub view: View,
}

/// A row of the column.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Row {
    /// The stage's own row (`0x4E0B50`).
    Stage(usize),
    Event(EventRow),
}

impl Row {
    pub fn view(&self) -> View {
        match self {
            Row::Stage(stage) => STAGE_VIEWS.get(*stage).copied().unwrap_or_default(),
            Row::Event(event) => event.view,
        }
    }

    pub fn event(&self) -> Option<&EventRow> {
        match self {
            Row::Event(event) => Some(event),
            Row::Stage(_) => None,
        }
    }
}

/// The pages (`0x4CBF80`): the stages from 1 whose gates have latched
/// (`latched[stage]`), up to the first that has not.
pub fn pages(latched: &[bool]) -> Vec<usize> {
    (1..latched.len().min(8))
        .take_while(|&stage| latched[stage])
        .collect()
}

/// A page's rows (`0x4E0C30`, `0x4B1360`): the stage's own, then its events
/// when its gate has latched, each with its best from `records`.
pub fn rows(
    catalogue: &Catalogue,
    tracks: &[TrackRecord],
    records: &Records,
    stage: usize,
    latched: bool,
    done: &dyn Fn(u32) -> bool,
) -> Vec<Row> {
    let mut rows = vec![Row::Stage(stage)];
    if !latched {
        return rows;
    }
    let events = catalogue.events.iter().filter(|event| {
        let authored = i32::from(event.stage);
        (authored == stage as i32 || (stage == 1 && authored == 0)) && !DDAY.contains(&event.hash)
    });
    for event in events {
        let Some(slot) = event.tracks.first() else {
            continue;
        };
        let Some(track) = tracks.iter().find(|track| track.id == slot.track) else {
            continue;
        };
        if rows.len() > MAX_EVENTS {
            break;
        }
        // `0x4B149C`..`0x4B14C3`: a drift's best score into `+8`, any
        // other's best time into `+0xC`, by the first slot's track and
        // direction (`0x4FFDC0`).
        let backward = u8::from(slot.backward());
        let best = if event.race_type == 5 {
            Best::Score(records.best_score(slot.track, backward, Some(track.scores)))
        } else {
            Best::Ticks(i64::from(records.best_time(
                slot.track,
                backward,
                Some(track.times.map(crate::race_records::default_ticks)),
            )))
        };
        rows.push(Row::Event(EventRow {
            event: event.index,
            hash: event.hash,
            race_type: event.race_type,
            track: slot.track,
            done: done(event.hash),
            length: track.length,
            best,
            view: track.view,
        }));
    }
    rows
}

/// The race type's label (`0x496D10`): its hash, set on the value by
/// `0x50C900`; a type with none the upper-case hash (`0x505450`) of the
/// executable's "Untitled Race" (`0x78F734`), which no language file
/// holds, so the package's own text stays.
pub fn type_name(race_type: u8) -> u32 {
    match race_type {
        0 => 0x268D_063C,
        1 => 0xBA61_3729,
        2 => 0x0FDA_6758,
        4 => 0x40C9_1BA7,
        5 => 0x59EC_B2C2,
        _ => UNTITLED,
    }
}

/// `0x505450("Untitled Race")`, the upper-case `bStringHash`.
pub const UNTITLED: u32 = 0xAFC5_D403;

/// The panel's four labels and values (`0x496D70`; the stage's row blanks
/// them, `0x496EF0`), as the original sets them: the labels, the status
/// and the type by their hashes (`0x50C900`), `None` where a file lacks
/// one, which leaves the package's own text; the distance `%$.2f %s` with
/// the units' word as `0x4FFA80` reads it, the default string where a file
/// lacks it. No English is typed in their place.
pub fn panel(
    row: &Row,
    units: u8,
    strings: &crate::language::Strings,
) -> [(Option<String>, Option<String>); 4] {
    let Row::Event(event) = row else {
        return std::array::from_fn(|_| (Some(String::new()), Some(String::new())));
    };
    let label = |hash: u32| strings.get(hash).map(str::to_string);
    // `%$.2f %s` of the metres times 0.001, and 0.62137 more in miles
    // (the units byte `0x83AA1A` 0), as Quick Race's.
    let km = event.length as f32 * 0.001;
    let distance = if units == 0 {
        format!("{:.2} {}", km * 0.621_37, strings.resolve(MILES))
    } else {
        format!("{km:.2} {}", strings.resolve(KILOMETRES))
    };
    let best = match event.best {
        Best::Score(score) => (
            label(string::BEST_SCORE),
            Some(feng::money(score.max(0) as u32)),
        ),
        Best::Ticks(ticks) => (
            label(if matches!(event.race_type, 1 | 4) {
                string::BEST_TIME
            } else {
                string::BEST_LAP
            }),
            Some(crate::race_hud::time_text(ticks, 0)),
        ),
    };
    [
        (
            label(string::EVENT_STATUS),
            label(if event.done {
                string::COMPLETED
            } else {
                string::NOT_COMPLETED
            }),
        ),
        (label(string::RACE_TYPE), label(type_name(event.race_type))),
        (label(string::DISTANCE), Some(distance)),
        best,
    ]
}

/// A press the screen answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    Left,
    Right,
    Up,
    Down,
    Accept,
    Back,
}

/// What a press did: its sound, an event to ask to race, or back to the
/// crib.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reply {
    pub sound: Option<(Action, Control)>,
    pub ask: Option<usize>,
    pub back: bool,
}

/// The screen as it stands.
#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    /// Each page's stage and rows.
    pub pages: Vec<(usize, Vec<Row>)>,
    pub page: usize,
    pub selected: usize,
    /// The screen's clock, seconds.
    pub clock: f32,
    /// When the selection last changed (`+0x22C`), until its map is asked.
    pub stamp: Option<f32>,
    /// The view the zoom reads (`+8`) and the map it wants (`+0xC`).
    pub view: View,
    /// The map bound to the image (`+0x1C`); `None` before the first.
    pub bound: Option<i32>,
    /// A map that could not be read, not asked again.
    pub refused: Option<i32>,
    /// The zoom's timer, seconds left (`+0x28`), and an instant crop
    /// pending (`+0x2C`).
    pub zoom: f32,
    pub instant: bool,
    /// The image's UV as last set.
    pub uv: [f32; 4],
    /// The column's slide.
    pub slide: feng::scroller::Slide,
}

impl Screen {
    /// The screen opened (`0x4EE690`): its pages, the first's first row,
    /// the map asked for 0.3 s on.
    pub fn open(
        catalogue: &Catalogue,
        tracks: &[TrackRecord],
        records: &Records,
        latched: &[bool],
        done: &dyn Fn(u32) -> bool,
    ) -> Screen {
        let mut stages = pages(latched);
        if stages.is_empty() {
            // No gate latched: page 1's own row alone (`0x4B1360` lists
            // nothing for a stage not latched; ours, the original never
            // opens it so).
            stages.push(1);
        }
        let pages = stages
            .into_iter()
            .map(|stage| {
                let latched = latched.get(stage).copied().unwrap_or(false);
                (
                    stage,
                    rows(catalogue, tracks, records, stage, latched, done),
                )
            })
            .collect();
        Screen {
            pages,
            page: 0,
            selected: 0,
            clock: 0.0,
            stamp: Some(0.0),
            view: View::default(),
            bound: None,
            refused: None,
            zoom: 0.0,
            instant: false,
            uv: [0.0, 0.0, 1.0, 1.0],
            slide: feng::scroller::Slide {
                elapsed: feng::scroller::SLIDE_SECONDS,
                ..Default::default()
            },
        }
    }

    pub fn rows(&self) -> &[Row] {
        self.pages.get(self.page).map_or(&[], |(_, rows)| rows)
    }

    pub fn stage(&self) -> usize {
        self.pages.get(self.page).map_or(1, |&(stage, _)| stage)
    }

    pub fn row(&self) -> Option<&Row> {
        self.rows().get(self.selected)
    }

    /// The selected row's event, its catalogue index.
    pub fn selected_event(&self) -> Option<usize> {
        self.row()?.event().map(|event| event.event)
    }

    /// The help bar's mask with this package's (`0x8401`): Select Event
    /// added on an event's row.
    pub fn help_mask(&self, mask: u32) -> u32 {
        if self.selected_event().is_some() {
            mask | SELECT_EVENT
        } else {
            mask
        }
    }

    /// `0x4E0F60`'s answer to a press.
    pub fn press(&mut self, input: Input) -> Reply {
        let rows = self.rows().len();
        let step = |sound: Action| Reply {
            sound: Some((sound, Control::Scrollbar)),
            ..Reply::default()
        };
        match input {
            Input::Left | Input::Right => {
                let forward = input == Input::Right;
                if (forward && self.page + 1 >= self.pages.len()) || (!forward && self.page == 0) {
                    return Reply::default();
                }
                self.page = if forward {
                    self.page + 1
                } else {
                    self.page - 1
                };
                self.selected = 0;
                self.stamp = Some(self.clock);
                self.slide.retarget(column_target(0));
                step(if forward { Action::Right } else { Action::Left })
            }
            Input::Up | Input::Down => {
                let down = input == Input::Down;
                if (down && self.selected + 1 >= rows) || (!down && self.selected == 0) {
                    return Reply::default();
                }
                self.selected = if down {
                    self.selected + 1
                } else {
                    self.selected - 1
                };
                self.stamp = Some(self.clock);
                self.slide.retarget(column_target(self.selected));
                step(if down { Action::Down } else { Action::Up })
            }
            Input::Accept => match self.selected_event() {
                Some(event) => Reply {
                    sound: Some((Action::Select, Control::Generic)),
                    ask: Some(event),
                    back: false,
                },
                None => Reply::default(),
            },
            Input::Back => Reply {
                sound: Some((Action::Back, Control::Generic)),
                ask: None,
                back: true,
            },
        }
    }

    /// A frame of `seconds` (`0x4CDD40`): the map to read now, if any. Read
    /// it and say so with [`Screen::loaded`].
    pub fn tick(&mut self, seconds: f32) -> Option<i32> {
        let seconds = seconds.max(0.0);
        self.clock += seconds;
        self.slide.step(seconds);
        if let Some(stamp) = self.stamp {
            if self.clock - stamp >= MAP_WAIT {
                self.stamp = None;
                self.view = self.row().map(Row::view).unwrap_or_default();
            }
        }
        let wanted = self.view.track;
        if wanted != 0 && self.bound != Some(wanted) && self.refused != Some(wanted) {
            return Some(wanted);
        }
        if self.bound == Some(wanted) && wanted != 0 {
            if self.instant {
                self.uv = self.view.uv(1.0);
                self.instant = false;
            } else if self.zoom > 0.0 {
                self.zoom = (self.zoom - seconds).max(0.0);
                if self.zoom > 0.0 && self.zoom <= ZOOM_MOVE {
                    self.uv = self.view.uv(1.0 - self.zoom / ZOOM_MOVE);
                }
            }
        }
        None
    }

    /// The map asked for by [`Screen::tick`] read (`ok`) or not; read, it is
    /// bound and its zoom starts (`0x4B4B80`).
    pub fn loaded(&mut self, track: i32, ok: bool) {
        if !ok {
            self.refused = Some(track);
            return;
        }
        self.bound = Some(track);
        self.instant = false;
        if self.view.size == 0.0 {
            self.zoom = 0.0;
            self.uv = self.view.uv(0.0);
        } else if !self.view.instant {
            self.zoom = ZOOM_SECONDS;
            self.uv = self.view.uv(0.0);
        } else {
            self.zoom = 0.0;
            self.uv = self.view.uv(1.0);
            self.instant = true;
        }
    }

    /// The texture's hash for a map, `TRACKMAP<id>`.
    pub fn map_name(track: i32) -> String {
        format!("TRACKMAP{track}")
    }

    /// What the package shows, `ms` into the screen.
    pub fn changes(
        &self,
        package: &Package,
        units: u8,
        strings: &crate::language::Strings,
        ms: f32,
    ) -> Changes {
        let mut changes = Changes::default();
        let rows = self.rows();
        // `0x4CC05E`: "Stage %d" as `0x4FFA80` reads it, printed by
        // `0x50C960`.
        let title = strings
            .resolve(string::STAGE)
            .replacen("%d", &self.stage().to_string(), 1);
        changes.by_hash.entry(object::STAGE).or_default().text = Some(title);
        for (hash, hidden) in [
            (object::PAGE_LEFT, self.page == 0),
            (object::PAGE_RIGHT, self.page + 1 >= self.pages.len()),
            (object::ROW_UP, self.selected == 0),
            (object::ROW_DOWN, self.selected + 1 >= rows.len()),
        ] {
            changes.by_hash.entry(hash).or_default().hidden = Some(hidden);
        }
        column(
            &mut changes,
            package,
            rows.len(),
            self.selected,
            self.slide.at(),
        );
        changes.object(object::HIGHLIGHT).script =
            Some((feng::feng_hash("ANIMATE"), ms.rem_euclid(1200.0)));
        if let Some(row) = self.row() {
            for (n, (label, value)) in panel(row, units, strings).into_iter().enumerate() {
                if label.is_some() {
                    changes.by_hash.entry(object::LABELS[n]).or_default().text = label;
                }
                if value.is_some() {
                    changes.by_hash.entry(object::VALUES[n]).or_default().text = value;
                }
            }
        }
        let map = changes.by_hash.entry(object::MAP).or_default();
        match self.bound {
            Some(track) => {
                map.hidden = Some(false);
                map.texture = Some(feng::feng_hash(&Self::map_name(track)));
                map.uv = Some(self.uv);
            }
            None => map.hidden = Some(true),
        }
        feng::touch_layout::set(
            package,
            feng::touch_layout::Rows::Column {
                name: object::ICONS.to_string(),
                selected: self.selected,
                steps: [object::ROW_UP, object::ROW_DOWN],
                pages: [object::PAGE_LEFT, object::PAGE_RIGHT],
            },
        );
        changes
    }
}

/// The slide that rests with `selected` at the template.
fn column_target(selected: usize) -> f32 {
    -(selected as f32) * (16.0 + SPACING)
}

/// The column (`EVENT_ICONS`, `0x5435D0`): slot `k` row `k`, the selection
/// at `MINI_MASTER`, which is hidden, `pitch` apart down; a slot past the
/// window is hidden and one near its edge fades. The side scrollbar's
/// handle down its backing by the selection (`0x538080`, `0x52E320`), its
/// handle and arrows hidden for a single row.
fn column(changes: &mut Changes, package: &Package, count: usize, selected: usize, slide: f32) {
    let ([x, y], size) = feng::master(package, object::MASTER, ([-264.0, 24.0], [16.0, 16.0]));
    changes.object(object::MASTER).hidden = Some(true);
    let pitch = size[1] + SPACING;
    let half = WINDOW * 0.5;
    for (slot, &at) in feng::slot_objects(package, object::ICONS)
        .iter()
        .enumerate()
    {
        let change = changes.by_index.entry(at).or_default();
        let centre = y + slide + slot as f32 * pitch;
        let off = (centre - y).abs();
        if slot >= count || off > half {
            change.hidden = Some(true);
            continue;
        }
        change.hidden = Some(false);
        change.texture = Some(ICON);
        change.position = Some([x, centre]);
        let fade = ((half - off) / pitch).clamp(0.0, 1.0);
        change.alpha = Some((fade * if slot == selected { 255.0 } else { 180.0 }).round() as u8);
    }
    let (backing, backing_size) =
        feng::master(package, object::BACKING, ([-286.0, 22.0], [8.0, 290.0]));
    let (_, handle_size) = feng::master(package, "SideScrollBar_Handle", ([0.0; 2], [16.0; 2]));
    let handle = changes.by_hash.entry(object::HANDLE).or_default();
    if count <= 1 {
        handle.hidden = Some(true);
        return;
    }
    let top = backing[1] - backing_size[1] * 0.5;
    let step = (backing_size[1] - handle_size[1]) / (count - 1) as f32;
    handle.position = Some([
        backing[0],
        top + handle_size[1] * 0.5 + step * selected as f32,
    ]);
}

#[cfg(test)]
mod tests {
    use super::*;

    const GLOBALB: &str = "../nfsu2/GLOBAL/GLOBALB.BUN";

    fn data() -> Option<(Catalogue, Vec<TrackRecord>)> {
        let globalb = std::fs::read(GLOBALB).ok()?;
        Some((Catalogue::parse(&globalb)?, track_records(&globalb)))
    }

    fn package() -> Option<Package> {
        let raw = std::fs::read("../nfsu2/FRONTEND/FrontB.lzc").ok()?;
        let bundle = if raw.starts_with(b"JDLZ") {
            gizmo_nfs::compression::decompress(&raw).ok()?
        } else {
            raw
        };
        feng::packages(&bundle)
            .into_iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(PACKAGE))
            .map(|(_, body)| Package::parse(&body))
    }

    fn english() -> Option<&'static crate::language::Strings> {
        static STRINGS: std::sync::OnceLock<Option<crate::language::Strings>> =
            std::sync::OnceLock::new();
        STRINGS
            .get_or_init(|| {
                std::fs::read("../nfsu2/LANGUAGES/English.bin")
                    .ok()
                    .map(|bytes| crate::language::Strings::parse(&bytes))
            })
            .as_ref()
    }

    /// The pages are the latched stages from 1, up to the first gap.
    #[test]
    fn the_pages_are_the_latched_stages() {
        let latched = |stages: &[usize]| {
            let mut flags = [false; 8];
            for &stage in stages {
                flags[stage] = true;
            }
            flags
        };
        assert_eq!(pages(&latched(&[])), Vec::<usize>::new());
        assert_eq!(pages(&latched(&[0])), Vec::<usize>::new());
        assert_eq!(pages(&latched(&[1])), vec![1]);
        assert_eq!(pages(&latched(&[1, 2, 3])), vec![1, 2, 3]);
        assert_eq!(pages(&latched(&[1, 3])), vec![1]);
        assert_eq!(
            pages(&latched(&[1, 2, 3, 4, 5, 6, 7])),
            (1..8).collect::<Vec<_>>()
        );
    }

    /// The zoom's UV: the whole map at 0, the crop at 1, eased between.
    #[test]
    fn the_zoom_runs_from_the_whole_map_to_the_crop() {
        let view = View {
            x: 131.0,
            y: 202.0,
            size: 256.0,
            track: 4011,
            instant: false,
        };
        assert_eq!(view.uv(0.0), [0.0, 0.0, 1.0, 1.0]);
        let crop = view.uv(1.0);
        let want = [131.0 / 512.0, 202.0 / 512.0, 387.0 / 512.0, 458.0 / 512.0];
        for (got, want) in crop.iter().zip(want) {
            assert!((got - want).abs() < 1e-6, "{crop:?}");
        }
        // Halfway: sin(pi/4) of the way.
        let f = std::f32::consts::FRAC_1_SQRT_2;
        let half = view.uv(0.5);
        assert!((half[0] - 131.0 * f / 512.0).abs() < 1e-6, "{half:?}");
        let side = 512.0 - 256.0 * f;
        assert!(
            (half[2] - (131.0 * f + side) / 512.0).abs() < 1e-6,
            "{half:?}"
        );
    }

    fn screen_of(rows: Vec<Row>, pages: usize) -> Screen {
        let mut screen = Screen::open(
            &Catalogue::default(),
            &[],
            &Records::default(),
            &[false, true, true, true, false, false, false, false],
            &|_| false,
        );
        screen.pages = (1..=pages).map(|stage| (stage, rows.clone())).collect();
        screen
    }

    fn event_row(event: usize, track: i16, view: View) -> Row {
        Row::Event(EventRow {
            event,
            hash: 0x1234_0000 + event as u32,
            race_type: 1,
            track,
            done: false,
            length: 1000,
            best: Best::Ticks(0),
            view,
        })
    }

    /// LEFT and RIGHT step the stages and UP and DOWN the rows, neither
    /// wrapping, each with the scrollbar's sound; Accept asks on an event
    /// alone; BACK goes back.
    #[test]
    fn the_presses_are_the_originals() {
        let view = View {
            x: 131.0,
            y: 202.0,
            size: 256.0,
            track: 4011,
            instant: false,
        };
        let rows = vec![
            Row::Stage(1),
            event_row(7, 4011, view),
            event_row(9, 4011, view),
        ];
        let mut screen = screen_of(rows, 2);
        assert_eq!(screen.press(Input::Up), Reply::default());
        assert_eq!(screen.press(Input::Left), Reply::default());
        assert_eq!(screen.press(Input::Accept), Reply::default());
        assert_eq!(screen.help_mask(0x8401), 0x8401);
        let down = screen.press(Input::Down);
        assert_eq!(down.sound, Some((Action::Down, Control::Scrollbar)));
        assert_eq!((screen.selected, screen.selected_event()), (1, Some(7)));
        assert_eq!(screen.help_mask(0x8401), 0x200_8401);
        screen.press(Input::Down);
        assert_eq!(screen.press(Input::Down), Reply::default());
        assert_eq!(
            screen.press(Input::Up).sound,
            Some((Action::Up, Control::Scrollbar))
        );
        assert_eq!(
            screen.press(Input::Accept),
            Reply {
                sound: Some((Action::Select, Control::Generic)),
                ask: Some(7),
                back: false,
            }
        );
        let right = screen.press(Input::Right);
        assert_eq!(right.sound, Some((Action::Right, Control::Scrollbar)));
        assert_eq!((screen.page, screen.selected, screen.stage()), (1, 0, 2));
        assert_eq!(screen.press(Input::Right), Reply::default());
        assert_eq!(
            screen.press(Input::Left).sound,
            Some((Action::Left, Control::Scrollbar))
        );
        assert_eq!(
            screen.press(Input::Back),
            Reply {
                sound: Some((Action::Back, Control::Generic)),
                ask: None,
                back: true,
            }
        );
    }

    /// The map is asked 0.3 s after a choice; bound, the whole map stands
    /// 0.5 s and then zooms to the crop over 0.5 s; a view of size 0 stays
    /// whole; until bound the last stands.
    #[test]
    fn the_map_is_asked_late_and_zooms() {
        let crop = View {
            x: 131.0,
            y: 202.0,
            size: 256.0,
            track: 4011,
            instant: false,
        };
        let whole = View {
            size: 0.0,
            track: 4201,
            ..crop
        };
        let rows = vec![
            Row::Stage(1),
            event_row(7, 4011, crop),
            event_row(9, 4201, whole),
        ];
        let mut screen = screen_of(rows, 1);
        assert_eq!(screen.tick(0.2), None);
        assert_eq!(screen.tick(0.11), Some(4500));
        screen.loaded(4500, true);
        assert_eq!(screen.bound, Some(4500));
        assert_eq!(screen.uv, [0.0, 0.0, 1.0, 1.0]);
        screen.press(Input::Down);
        assert_eq!(screen.tick(0.1), None);
        assert_eq!(screen.tick(0.25), Some(4011));
        // Not read yet: the old map stands.
        assert_eq!(screen.bound, Some(4500));
        screen.loaded(4011, true);
        assert_eq!(screen.uv, [0.0, 0.0, 1.0, 1.0]);
        assert_eq!(screen.tick(0.4), None);
        assert_eq!(screen.uv, [0.0, 0.0, 1.0, 1.0]);
        screen.tick(0.35);
        let at = crop.uv(1.0 - 0.25 / 0.5);
        for (got, want) in screen.uv.iter().zip(at) {
            assert!((got - want).abs() < 1e-5, "{:?}", screen.uv);
        }
        screen.tick(0.2);
        screen.tick(0.2);
        assert_eq!(screen.zoom, 0.0);
        screen.press(Input::Down);
        screen.tick(0.3);
        assert_eq!(screen.tick(0.0), Some(4201));
        screen.loaded(4201, false);
        assert_eq!((screen.bound, screen.tick(0.1)), (Some(4011), None));
    }

    /// A row's best is the profile's records (`0x4B1360` through
    /// `race_records`): a race's least time of its first slot's track and
    /// direction, any laps, a drift's most points; none, the track's 0.
    #[test]
    fn a_rows_best_is_the_records() {
        use crate::race_records::{Run, SCORE};
        let Some((catalogue, tracks)) = data() else {
            return;
        };
        let events = |records: &Records| -> Vec<EventRow> {
            (1..=5)
                .flat_map(|stage| rows(&catalogue, &tracks, records, stage, true, &|_| false))
                .filter_map(|row| row.event().copied())
                .collect()
        };
        let plain = events(&Records::default());
        let race = plain.iter().find(|row| row.race_type != 5).expect("a race");
        let drift = plain
            .iter()
            .find(|row| row.race_type == 5)
            .expect("a drift");
        assert_eq!((race.best, drift.best), (Best::Ticks(0), Best::Score(0)));
        let backward = |row: &EventRow| {
            let slot = catalogue.events[row.event].tracks[0];
            assert_eq!(slot.track, row.track);
            u8::from(slot.backward())
        };
        let mut records = Records::default();
        for (laps, time) in [(2, 300_000), (3, 280_000)] {
            records.register(&Run {
                kind: Some(3),
                track: race.track,
                backward: backward(race),
                laps,
                time,
                style: 0.0,
                lap_points: 0.0,
            });
        }
        records.register(&Run {
            kind: Some(SCORE),
            track: drift.track,
            backward: backward(drift),
            laps: 3,
            time: 0,
            style: 50_000.0,
            lap_points: 12_345.6,
        });
        let with = events(&records);
        let best = |row: &EventRow| with.iter().find(|r| r.event == row.event).unwrap().best;
        assert_eq!(best(race), Best::Ticks(280_000));
        assert_eq!(best(drift), Best::Score(12_345));
    }

    /// Page 1 lists stage 0's and 1's events, D-Day's two left out, each a
    /// track of the table; a stage not latched only its own row.
    #[test]
    fn the_rows_are_the_stages_events() {
        let Some((catalogue, tracks)) = data() else {
            return;
        };
        let won = |hash: u32| hash == catalogue.events[175].hash;
        let rows = rows(&catalogue, &tracks, &Records::default(), 1, true, &won);
        assert_eq!(rows[0], Row::Stage(1));
        assert!(rows.len() > 1 && rows.len() <= MAX_EVENTS + 1);
        for row in &rows[1..] {
            let event = row.event().unwrap();
            let authored = &catalogue.events[event.event];
            assert!(
                authored.stage == 0 || authored.stage == 1,
                "{}",
                authored.name
            );
            assert!(!DDAY.contains(&event.hash));
            assert!(tracks.iter().any(|track| track.id == event.track));
        }
        let names: Vec<&str> = rows[1..]
            .iter()
            .map(|row| catalogue.events[row.event().unwrap().event].name.as_str())
            .collect();
        assert!(!names.is_empty(), "{names:?}");
        let order: Vec<usize> = rows[1..]
            .iter()
            .map(|row| row.event().unwrap().event)
            .collect();
        assert!(order.windows(2).all(|pair| pair[0] < pair[1]));
        assert_eq!(
            super::rows(&catalogue, &tracks, &Records::default(), 2, false, &won),
            vec![Row::Stage(2)]
        );
        // Stage 2's own: none of stage 0's.
        let two = super::rows(&catalogue, &tracks, &Records::default(), 2, true, &won);
        assert!(two[1..]
            .iter()
            .all(|row| { catalogue.events[row.event().unwrap().event].stage == 2 }));
        assert!(two
            .iter()
            .any(|row| row.event().is_some_and(|event| event.done)));
    }

    /// The panel: the stage's row blank; an event's status, type, distance
    /// and best, in English; with no strings at all, the labels left to the
    /// package and the units the default string's nothing.
    #[test]
    fn the_panel_reads_as_the_original() {
        let Some(english) = english() else {
            return;
        };
        let view = View::default();
        let blank = (Some(String::new()), Some(String::new()));
        assert_eq!(
            panel(&Row::Stage(1), 0, english),
            [blank.clone(), blank.clone(), blank.clone(), blank]
        );
        let Row::Event(mut sprint) = event_row(7, 4101, view) else {
            unreachable!()
        };
        sprint.length = 4419;
        let pair = |a: &str, b: &str| (Some(a.to_string()), Some(b.to_string()));
        let got = panel(&Row::Event(sprint), 0, english);
        assert_eq!(got[0], pair("Event Status", "Not Completed"));
        assert_eq!(got[1], pair("Race Type:", "Sprint"));
        assert_eq!(got[2], pair("Distance:", "2.75 mi"));
        // Quick Race's line, the same words and numbers.
        let words = |hash| english.get(hash).unwrap_or("").to_string();
        assert_eq!(
            got[2].1.as_deref(),
            Some(&*crate::quick_race_tracks::length_text(4419, 0, &words))
        );
        assert_eq!(
            panel(&Row::Event(sprint), 1, english)[2].1.as_deref(),
            Some(&*crate::quick_race_tracks::length_text(4419, 1, &words))
        );
        assert_eq!(got[3], pair("Best Time:", "0.00"));
        let circuit = EventRow {
            race_type: 0,
            done: true,
            best: Best::Ticks(4000 * 75 + 2000),
            ..sprint
        };
        let got = panel(&Row::Event(circuit), 1, english);
        assert_eq!(got[0].1.as_deref(), Some("Completed"));
        assert_eq!(got[2].1.as_deref(), Some("4.42 km"));
        assert_eq!(got[3], pair("Best Lap:", " 1:15.50"));
        let drift = EventRow {
            race_type: 5,
            best: Best::Score(12345),
            ..sprint
        };
        let got = panel(&Row::Event(drift), 0, english);
        assert_eq!(got[1].1.as_deref(), Some("Drift"));
        assert_eq!(got[3], pair("Best Score:", "12,345"));
        // Type 3's label is in no file: the package's own text stays.
        let untitled = EventRow {
            race_type: 3,
            ..sprint
        };
        assert_eq!(panel(&Row::Event(untitled), 0, english)[1].1, None);
        let none = crate::language::Strings::default();
        let bare = panel(&Row::Event(drift), 0, &none);
        assert!(bare.iter().all(|(label, _)| label.is_none()), "{bare:?}");
        assert_eq!(bare[0].1, None);
        assert_eq!(bare[2].1.as_deref(), Some("2.75 "));
    }

    /// The package holds what the screen fills: the title, the arrows, the
    /// 80 slots, the map's image and the panel's four pairs.
    #[test]
    fn the_package_is_the_screens() {
        let Some(package) = package() else {
            return;
        };
        let has = |hash: u32| package.objects.iter().any(|o| o.hash == hash);
        for hash in [
            object::STAGE,
            object::PAGE_LEFT,
            object::PAGE_RIGHT,
            object::ROW_UP,
            object::ROW_DOWN,
            feng::feng_hash(object::BACKING),
            object::HANDLE,
            object::MAP,
        ]
        .into_iter()
        .chain(object::LABELS)
        .chain(object::VALUES)
        {
            assert!(has(hash), "{hash:08X}");
        }
        // The fifth label and value the comment would go to are not there.
        assert!(!has(0x4D2F_5C65) && !has(0x23EA_E8BD));
        assert_eq!(feng::slot_objects(&package, object::ICONS).len(), 80);
        assert_eq!(feng::feng_hash("U2_MINI_ICON"), ICON);
        assert_eq!(crate::help_bar::mask(PACKAGE), 0x8401);
        let view = View {
            x: 131.0,
            y: 202.0,
            size: 256.0,
            track: 4011,
            instant: false,
        };
        let rows = vec![
            Row::Stage(1),
            event_row(7, 4011, view),
            event_row(9, 4011, view),
        ];
        let mut screen = screen_of(rows, 2);
        screen.press(Input::Down);
        screen.tick(1.0);
        let Some(english) = english() else {
            return;
        };
        let changes = screen.changes(&package, 0, english, 0.0);
        assert_eq!(
            changes.by_hash[&object::STAGE].text.as_deref(),
            Some("Stage 1")
        );
        assert_eq!(changes.by_hash[&object::PAGE_LEFT].hidden, Some(true));
        assert_eq!(changes.by_hash[&object::PAGE_RIGHT].hidden, Some(false));
        assert_eq!(changes.by_hash[&object::ROW_UP].hidden, Some(false));
        assert_eq!(changes.by_hash[&object::ROW_DOWN].hidden, Some(false));
        assert_eq!(changes.by_hash[&object::MAP].hidden, Some(true));
        assert_eq!(
            changes.by_hash[&object::LABELS[0]].text.as_deref(),
            Some("Event Status")
        );
        let slots = feng::slot_objects(&package, object::ICONS);
        let shown: Vec<_> = slots
            .iter()
            .filter(|at| changes.by_index[at].hidden == Some(false))
            .collect();
        assert_eq!(shown.len(), 3);
        // The selection at the template, the first row a pitch above it.
        assert_eq!(changes.by_index[&slots[1]].position, Some([-264.0, 24.0]));
        assert_eq!(changes.by_index[&slots[0]].position, Some([-264.0, -12.0]));
        assert_eq!(changes.by_index[&slots[1]].texture, Some(ICON));
        // The handle halfway down the backing's 290, less its 16.
        let handle = changes.by_hash[&object::HANDLE].position.unwrap();
        let want = [-286.0, 22.0 - 145.0 + 8.0 + 137.0];
        assert!(
            (handle[0] - want[0]).abs() < 1e-3 && (handle[1] - want[1]).abs() < 1e-3,
            "{handle:?}"
        );
        assert!(matches!(
            feng::touch_layout::take(&package).last(),
            Some(feng::touch_layout::Rows::Column { selected: 1, .. })
        ));
    }
}
