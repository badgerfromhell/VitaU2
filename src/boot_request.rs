//! What the runtime starts into when it starts itself again (item 80): a
//! Test Run writes it before `sceAppMgrLoadExec` loads `app0:eboot.bin`
//! afresh, and the start reads it and removes it, so a request that fails
//! cannot start the runtime into the same failure again. With none, the
//! runtime starts in Bayview as it always has.
//!
//! The original swaps its world behind a loading screen (`0x5309E0` loads
//! the dyno scene, the test tracks and back, `DYNO.md` 6.5); the runtime
//! holds one region for its whole run (`track_region`), so it starts again.

/// Where the request is kept, beside the save.
pub const PATH: &str = concat!(env!("NFSU2_DATA_ROOT"), "/save/boot.txt");

/// What the original keeps in `.bss` for its whole run, which a start of
/// the runtime's own carries over in the request's file: the original's
/// races and Bayview are one run of the game, the runtime's each a start.
/// With no request the start is the game's, every count 0 as at the
/// original's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Carried {
    /// `0x82CB6C`: the racers' stereo counter (`car_sounds::StereoCounter`).
    pub stereo: u32,
    /// `0x82CB4C`: the AI engines' detune counter
    /// (`ai_engine_sound::Detune`).
    pub detune: i32,
    /// The music delegate's playlist (`0x459B80`'s object, which lives the
    /// original's whole run): `music_runtime::Carry`'s five words, the two
    /// bags' remaining songs and previous rows and the random helper. None
    /// at the game's own start.
    pub music: Option<[u32; 5]>,
    /// The main menu's Customize under way (`my_cars`): its My Cars slot and
    /// whether the car was made new, carried through the tuning's starts
    /// ([`Request::keeps_customize`]) and back to its garage; and whether
    /// it came from Quick Race's car screen (`0x83898C` 2), not the main
    /// menu's Customize (3).
    pub customize: Option<(usize, bool, bool)>,
    /// The session's cheats (ours, `cheat_codes::Session::words`): the
    /// original's table is a `.bss` global for its whole run, so a start of
    /// the runtime's own keeps it; all 0 for none. Never in the save.
    pub cheats: [u32; 4],
    /// `0x85BA67`: a career race started from the crib's World Map
    /// (`0x5325E0` sets it, every other race start `0x5322E0` clears it),
    /// which gives the race's pause its Return to World Map row
    /// (`race_pause`). Set before the crib's start relaunches, read and
    /// cleared by the race's.
    pub world_map: bool,
    /// The car's tuning profiles as tuning left them unsaved (Quit
    /// Tuning's Save question answered No, `0x1FAB5998`: on the car by
    /// `0x50FAE0`, no `0x4A3100`), or the working copies a tuning visit
    /// carries between the dyno and the test tracks: the start builds the
    /// car with them over the save's, which is not written with them.
    /// Read and cleared by the start.
    pub tuning: Option<Profiles>,
    /// A tuning visit's car profiles as the visit found them (the
    /// original's career car `+0x360`, which only `0x50FAE0` writes),
    /// carried through the visit's starts: what Quit Tuning's Save
    /// question compares the working copies with (`0x50FD10`) and what a
    /// leave with no question leaves on the car. Read and cleared by the
    /// start.
    pub tuning_stored: Option<Profiles>,
    /// The career's outrun cooldown (`0x85EF70 + 0x1AE4`, the career root's
    /// `+0x5D14`, `career_outrun`): the career reset's 30 s (`0x532830`)
    /// counted down in free roam, never saved, so it lives the original's
    /// run from race to race. The career's key (its save's path's CRC) and
    /// the seconds' bits; none at the game's own start, which is the
    /// profile's load and so the reset.
    pub outrun_cooldown: Option<(u32, u32)>,
    /// The memory card library's state (`0x836498`, `save_flow::Library`'s
    /// bits): its `0x100`, `0x400` and its mode at its last new save live
    /// the original's whole run, so the runtime's starts carry them. 0 at
    /// the game's own start, as the library's.
    pub card: u8,
    /// The career messages' two text counters (`0x86420C` the performance
    /// and visual ones', `0x864210` the magazines',
    /// `career_messages::CareerMessages::counted`): only their factory
    /// `0x5338C0` touches them, no reset and no save, so its texts take
    /// their turn through the original's whole run, race after race.
    pub sms: [u32; 2],
}

/// The five tuning profiles' bytes (`savegame::TUNING_BYTES` each).
pub type Profiles = [[u8; crate::savegame::TUNING_BYTES]; crate::savegame::TUNING_PROFILES];

/// A [`Profiles`] as one line's value: each profile's bytes in hex, the
/// five joined by commas.
fn profiles_text(profiles: &Profiles) -> String {
    profiles
        .iter()
        .map(|profile| {
            profile
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join(",")
}

/// [`profiles_text`] read back; anything short or unreadable is none.
fn profiles_parse(text: &str) -> Option<Profiles> {
    let mut profiles = [[0u8; crate::savegame::TUNING_BYTES]; crate::savegame::TUNING_PROFILES];
    let mut parts = text.split(',').map(str::trim);
    for profile in &mut profiles {
        let part = parts.next()?;
        if part.len() != profile.len() * 2 {
            return None;
        }
        for (at, byte) in profile.iter_mut().enumerate() {
            *byte = u8::from_str_radix(part.get(at * 2..at * 2 + 2)?, 16).ok()?;
        }
    }
    parts.next().is_none().then_some(profiles)
}

impl Carried {
    /// Nothing carried: the game's own start.
    pub const START: Carried = Carried {
        stereo: 0,
        detune: 0,
        music: None,
        customize: None,
        cheats: [0; 4],
        world_map: false,
        tuning: None,
        tuning_stored: None,
        outrun_cooldown: None,
        card: 0,
        sms: [0; 2],
    };

    /// The career's reset (`0x532830`, `career_outrun::CAREER_COOLDOWN`):
    /// a profile loaded (`0x5344D0`, the one already loaded too), made
    /// (state 1's Yes, `0x4F3780`) or the loaded one deleted (`0x4C6330`,
    /// `0x5346F0`) starts the outrun's cooldown from 30 s again.
    pub fn career_reset(&mut self) {
        self.outrun_cooldown = None;
    }

    /// Its lines, written after the request's.
    pub fn format(&self) -> String {
        let mut text = format!(
            "stereo_counter={}\ndetune_counter={}\n",
            self.stereo, self.detune
        );
        if let Some(words) = self.music {
            let words: Vec<String> = words.iter().map(u32::to_string).collect();
            text += &format!("music={}\n", words.join(","));
        }
        if let Some((slot, new, quick)) = self.customize {
            text += &format!("customize={slot},{},{}\n", u8::from(new), u8::from(quick));
        }
        if self.cheats != [0; 4] {
            let words: Vec<String> = self.cheats.iter().map(u32::to_string).collect();
            text += &format!("cheats={}\n", words.join(","));
        }
        if self.world_map {
            text += "world_map=1\n";
        }
        if let Some(profiles) = &self.tuning {
            text += &format!("tuning={}\n", profiles_text(profiles));
        }
        if let Some(profiles) = &self.tuning_stored {
            text += &format!("tuning_stored={}\n", profiles_text(profiles));
        }
        if let Some((key, seconds)) = self.outrun_cooldown {
            text += &format!("outrun_cooldown={key},{}\n", f32::from_bits(seconds));
        }
        if self.card != 0 {
            text += &format!("card={}\n", self.card);
        }
        if self.sms != [0; 2] {
            text += &format!("sms={},{}\n", self.sms[0], self.sms[1]);
        }
        text
    }

    /// The counts out of a request's file; one missing or unreadable is 0.
    pub fn parse(text: &str) -> Carried {
        Carried {
            stereo: field(text, "stereo_counter")
                .and_then(|v| v.parse().ok())
                .unwrap_or(0),
            detune: field(text, "detune_counter")
                .and_then(|v| v.parse().ok())
                .unwrap_or(0),
            music: field(text, "music").and_then(|v| {
                let words: Vec<u32> = v.split(',').map_while(|w| w.trim().parse().ok()).collect();
                words.try_into().ok()
            }),
            customize: field(text, "customize").and_then(|v| {
                let mut parts = v.split(',').map(str::trim);
                let slot = parts.next()?.parse().ok()?;
                let new = parts.next()? == "1";
                Some((slot, new, parts.next() == Some("1")))
            }),
            cheats: field(text, "cheats")
                .and_then(|v| {
                    let words: Vec<u32> =
                        v.split(',').map_while(|w| w.trim().parse().ok()).collect();
                    words.try_into().ok()
                })
                .unwrap_or([0; 4]),
            world_map: field(text, "world_map") == Some("1"),
            tuning: field(text, "tuning").and_then(profiles_parse),
            tuning_stored: field(text, "tuning_stored").and_then(profiles_parse),
            outrun_cooldown: field(text, "outrun_cooldown").and_then(|v| {
                let (key, seconds) = v.split_once(',')?;
                let seconds: f32 = seconds.trim().parse().ok()?;
                Some((key.trim().parse().ok()?, seconds.to_bits()))
            }),
            card: field(text, "card")
                .and_then(|v| v.parse().ok())
                .unwrap_or(0),
            sms: field(text, "sms")
                .and_then(|v| {
                    let (visual, magazine) = v.split_once(',')?;
                    Some([visual.trim().parse().ok()?, magazine.trim().parse().ok()?])
                })
                .unwrap_or([0; 2]),
        }
    }
}

/// A `key=value` line's value.
fn field<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines().find_map(|line| {
        let (k, v) = line.split_once('=')?;
        (k.trim() == key).then(|| v.trim())
    })
}

/// A Quick Race's car (N66, `quick_race_cars`): a stock car by its
/// `CarTypeInfo` index, the career garage's slot, the profile's My Cars
/// slot (`my_cars`), or a sponsor car by its preset's name hash
/// (`0x5163C0`, a type 6 cheat code's).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuickCar {
    Stock(u32),
    Career(usize),
    Mine(usize),
    Sponsor(u32),
}

impl QuickCar {
    /// As a request's line keeps it: `stock:25`, `career:2`, `mine:0`.
    pub fn format(self) -> String {
        match self {
            QuickCar::Stock(model) => format!("stock:{model}"),
            QuickCar::Career(slot) => format!("career:{slot}"),
            QuickCar::Mine(slot) => format!("mine:{slot}"),
            QuickCar::Sponsor(hash) => format!("sponsor:{hash}"),
        }
    }

    /// [`Self::format`]'s text read back.
    pub fn parse(text: &str) -> Option<QuickCar> {
        match text.split_once(':')? {
            ("stock", model) => Some(QuickCar::Stock(model.parse().ok()?)),
            ("career", slot) => Some(QuickCar::Career(slot.parse().ok()?)),
            ("mine", slot) => Some(QuickCar::Mine(slot.parse().ok()?)),
            ("sponsor", hash) => Some(QuickCar::Sponsor(hash.parse().ok()?)),
            _ => None,
        }
    }
}

/// Where to start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    /// Profile `profile`'s test track in Region G (`test_track::setup`),
    /// from the garage at shop door `door` (none from Jump to Garage).
    TestRun { profile: usize, door: Option<usize> },
    /// Back in Bayview, where the save left the car, in the tuning at
    /// profile `profile`: the garage's at `door`, or Jump to Garage's.
    Tuning { profile: usize, door: Option<usize> },
    /// Back in Bayview out of tuning (the test run's Quit Tuning), at the
    /// garage's door `door` on its Garage page, or where the save left the
    /// car.
    Garage { door: Option<usize> },
    /// Bayview where the save left the car, as with no request: the runtime
    /// starting itself again after its frames stopped drawing (item 86), so
    /// the start can say why, or back from a career race.
    Resume,
    /// Career event `event`'s race (`career_race`, N4): its track's region
    /// and grid, the race, and back to where the save left the car, the
    /// place it was engaged (`0x541160` keeps that pose). `intro`: started
    /// through the event's engage dialog, whose Accept (`0x499B50`) alone
    /// reads the event's intro movie (`0x4FFDD0`) and queues it
    /// (`0x53D630`); the crib's map (`0x4E1279`: `0x5032C0`, `0x541160`,
    /// `0x5325E0`), Next Race (`0x4BEC90`) and the debug start start the
    /// race without one. A file without the line reads as through the
    /// dialog.
    CareerRace { event: usize, intro: bool },
    /// Back from career event `event`'s race as [`Request::Resume`], its
    /// outro playing while Bayview loads (item 170, `movie_queue::race_outro`;
    /// `won` the race's result).
    Outro { event: usize, won: bool },
    /// The dyno as a scene (item 80, N8, `dyno_flow`): Region G at track
    /// 4706's marker, `DynoEnter` playing, then the tuning pages at Mode
    /// Select, or at profile `profile`'s MAIN when it is back from a test
    /// run; `door` the shop it was entered from.
    Dyno {
        profile: Option<usize>,
        door: Option<usize>,
    },
    /// Bayview in the other save (item 70, `savegame::path`): Developer >
    /// Streaming's Career stage moved between a number and Career, or its
    /// Start new career; where that save left the car, a new career's
    /// opening first.
    Mode,
    /// The front end's main menu (N66, `front_end`): back from a Quick
    /// Race, or Quit to Main Menu.
    MainMenu,
    /// Bayview with the crib's screen at its door, as the career's start
    /// after D-Day opens it: back from a race's Return to World Map
    /// (`race_pause`, `0x4A7CC0`: `UI_CareerCrib.fng`).
    Crib,
    /// A Quick Race (N66, `quick_race`): the race the menus set up, its car
    /// and gearbox; back to the main menu after it.
    QuickRace {
        setup: crate::quick_race::RaceSetup,
        car: QuickCar,
        manual: bool,
    },
    /// The main menu's Customize (`front_end` session `0x20`, `my_cars`):
    /// the front end's garage around My Cars slot `slot`, the car `from`
    /// makes new (a stock car or a career garage's) or, with none, the
    /// slot's own; back to the Customize car screen after it. `quick`: from
    /// Quick Race's car screen's BUTTON1 (`0x83898C` 2, `0x4FC1F0`), back
    /// to that screen.
    Customize {
        slot: usize,
        from: Option<QuickCar>,
        quick: bool,
    },
    /// The front end at the Customize car screen (session `0x20`): back
    /// from [`Request::Customize`].
    CustomizeCars,
    /// The front end at Quick Race's car screen (session 2): back from a
    /// [`Request::Customize`] it asked (`0x83898C` 2).
    QuickRaceCars,
}

impl Request {
    /// Whether a Customize under way goes on through this start: the
    /// tuning's test run and dyno, and the ways back to the garage.
    pub fn keeps_customize(&self) -> bool {
        matches!(
            self,
            Request::TestRun { .. }
                | Request::Dyno { .. }
                | Request::Tuning { .. }
                | Request::Garage { .. }
        )
    }

    /// Whether the start is the front end's: the main menu, or Customize's
    /// or Quick Race's car screen.
    pub fn front_end(&self) -> bool {
        matches!(
            self,
            Request::MainMenu | Request::CustomizeCars | Request::QuickRaceCars
        )
    }
}

/// A start that enters the career, as the original's `0x495A30` (the
/// career's entry), `0x54AF80` mode 6 (the opening's end) and `0x4C4F50`
/// do, each selecting D-Day's event (`0x5410E0`): the front end's Career
/// (its request filtered to none), a start of its own, or the Developer's
/// `Mode`. A race's return, the runtime's restart, tuning, test runs, the
/// dyno, a Quick Race and Customize are not.
pub fn career_entry(request: Option<&Request>) -> bool {
    match request {
        None | Some(Request::Mode) => true,
        Some(request) => request.front_end(),
    }
}

impl Request {
    /// `career_entry`'s table, kept beside the requests.
    #[cfg(test)]
    fn enters_career(&self) -> bool {
        career_entry(Some(self))
    }

    /// The request as its file holds it: one `key=value` a line.
    pub fn format(&self) -> String {
        let door = |door: Option<usize>| door.map_or("none".to_string(), |door| door.to_string());
        match *self {
            Request::TestRun { profile, door: at } => {
                format!("start=test_run\nprofile={profile}\ndoor={}\n", door(at))
            }
            Request::Tuning { profile, door: at } => {
                format!("start=tuning\nprofile={profile}\ndoor={}\n", door(at))
            }
            Request::Garage { door: at } => format!("start=garage\ndoor={}\n", door(at)),
            Request::Resume => "start=resume\n".to_string(),
            Request::Mode => "start=mode\n".to_string(),
            Request::MainMenu => "start=main_menu\n".to_string(),
            Request::Crib => "start=crib\n".to_string(),
            Request::QuickRace { setup, car, manual } => format!(
                "start=quick_race\nsetup={}\ncar={}\nmanual={}\n",
                setup.format(),
                car.format(),
                u8::from(manual)
            ),
            Request::Customize { slot, from, quick } => format!(
                "start=customize\nslot={slot}\nfrom={}\nquick={}\n",
                from.map_or("none".to_string(), QuickCar::format),
                u8::from(quick)
            ),
            Request::CustomizeCars => "start=customize_cars\n".to_string(),
            Request::QuickRaceCars => "start=quick_race_cars\n".to_string(),
            Request::CareerRace { event, intro } => format!(
                "start=career_race\nevent={event}\nintro={}\n",
                u8::from(intro)
            ),
            Request::Outro { event, won } => {
                format!("start=outro\nevent={event}\nwon={}\n", u8::from(won))
            }
            Request::Dyno { profile, door: at } => format!(
                "start=dyno\nprofile={}\ndoor={}\n",
                profile.map_or("none".to_string(), |profile| profile.to_string()),
                door(at)
            ),
        }
    }

    /// A request out of its file; `None` for anything else.
    pub fn parse(text: &str) -> Option<Request> {
        let value = |key: &str| field(text, key);
        let profile = value("profile")
            .and_then(|v| v.parse::<usize>().ok())
            .map(|profile| profile.min(4));
        let door = value("door").and_then(|v| v.parse::<usize>().ok());
        match value("start")? {
            "test_run" => Some(Request::TestRun {
                profile: profile?,
                door,
            }),
            "tuning" => Some(Request::Tuning {
                profile: profile?,
                door,
            }),
            "garage" => Some(Request::Garage { door }),
            "resume" => Some(Request::Resume),
            "mode" => Some(Request::Mode),
            "main_menu" => Some(Request::MainMenu),
            "crib" => Some(Request::Crib),
            "quick_race" => Some(Request::QuickRace {
                setup: crate::quick_race::RaceSetup::parse(value("setup")?)?,
                car: QuickCar::parse(value("car")?)?,
                manual: value("manual")? == "1",
            }),
            "customize" => Some(Request::Customize {
                slot: value("slot")?.parse().ok()?,
                from: match value("from")? {
                    "none" => None,
                    car => Some(QuickCar::parse(car)?),
                },
                quick: value("quick") == Some("1"),
            }),
            "customize_cars" => Some(Request::CustomizeCars),
            "quick_race_cars" => Some(Request::QuickRaceCars),
            "career_race" => Some(Request::CareerRace {
                event: value("event")?.parse().ok()?,
                intro: value("intro") != Some("0"),
            }),
            "dyno" => Some(Request::Dyno { profile, door }),
            "outro" => Some(Request::Outro {
                event: value("event")?.parse().ok()?,
                won: value("won")? == "1",
            }),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The starts that select D-Day's event (`0x5410E0`) and those that
    /// do not.
    #[test]
    fn the_career_entries() {
        assert!(career_entry(None));
        assert!(Request::Mode.enters_career());
        assert!(Request::MainMenu.enters_career());
        for request in [
            Request::Resume,
            Request::Outro {
                event: 3,
                won: true,
            },
            Request::CareerRace {
                event: 3,
                intro: true,
            },
            Request::Garage { door: None },
            Request::Tuning {
                profile: 0,
                door: None,
            },
            Request::TestRun {
                profile: 0,
                door: None,
            },
            Request::Dyno {
                profile: None,
                door: None,
            },
        ] {
            assert!(!request.enters_career(), "{request:?}");
        }
    }

    #[test]
    fn a_request_reads_back() {
        for request in [
            Request::TestRun {
                profile: 2,
                door: Some(7),
            },
            Request::TestRun {
                profile: 0,
                door: None,
            },
            Request::Tuning {
                profile: 4,
                door: Some(0),
            },
            Request::Garage { door: Some(3) },
            Request::Garage { door: None },
            Request::Resume,
            Request::Mode,
            Request::MainMenu,
            Request::Crib,
            Request::QuickRace {
                setup: crate::quick_race::RaceSetup {
                    kind: 4,
                    track: 4701,
                    reverse: true,
                    laps: 3,
                    opponents: 5,
                    difficulty: 2,
                    catch_up: true,
                    traffic: 1,
                    lap_knockout: false,
                },
                car: QuickCar::Career(2),
                manual: true,
            },
            Request::QuickRace {
                setup: crate::quick_race::RaceSetup {
                    kind: 2,
                    track: 4201,
                    reverse: false,
                    laps: 1,
                    opponents: 1,
                    difficulty: 0,
                    catch_up: false,
                    traffic: 0,
                    lap_knockout: false,
                },
                car: QuickCar::Stock(25),
                manual: false,
            },
            // A Lap KO rides with its circuit's setup (`race_knockout`).
            Request::QuickRace {
                setup: crate::quick_race::RaceSetup {
                    kind: 0,
                    track: 4705,
                    reverse: false,
                    laps: 3,
                    opponents: 3,
                    difficulty: 1,
                    catch_up: false,
                    traffic: 0,
                    lap_knockout: true,
                },
                car: QuickCar::Stock(3),
                manual: false,
            },
            Request::QuickRace {
                setup: crate::quick_race::RaceSetup {
                    kind: 1,
                    track: 4402,
                    reverse: false,
                    laps: 1,
                    opponents: 3,
                    difficulty: 1,
                    catch_up: false,
                    traffic: 0,
                    lap_knockout: false,
                },
                car: QuickCar::Mine(4),
                manual: true,
            },
            Request::QuickRace {
                setup: crate::quick_race::RaceSetup {
                    kind: 0,
                    track: 4402,
                    reverse: false,
                    laps: 2,
                    opponents: 3,
                    difficulty: 1,
                    catch_up: false,
                    traffic: 0,
                    lap_knockout: false,
                },
                car: QuickCar::Sponsor(0x9E37_79B9),
                manual: false,
            },
            Request::Customize {
                slot: 3,
                from: Some(QuickCar::Stock(25)),
                quick: false,
            },
            Request::Customize {
                slot: 0,
                from: Some(QuickCar::Career(1)),
                quick: true,
            },
            Request::Customize {
                slot: 9,
                from: None,
                quick: false,
            },
            Request::CustomizeCars,
            Request::QuickRaceCars,
            Request::CareerRace {
                event: 175,
                intro: true,
            },
            Request::CareerRace {
                event: 175,
                intro: false,
            },
            Request::Outro {
                event: 105,
                won: true,
            },
            Request::Outro {
                event: 209,
                won: false,
            },
            Request::Dyno {
                profile: None,
                door: Some(2),
            },
            Request::Dyno {
                profile: Some(3),
                door: None,
            },
        ] {
            assert_eq!(Request::parse(&request.format()), Some(request));
        }
        assert_eq!(Request::parse("start=test_run\n"), None);
        assert_eq!(Request::parse("start=career_race\n"), None);
        // A request written before `intro` was: through the dialog.
        assert_eq!(
            Request::parse("start=career_race\nevent=175\n"),
            Some(Request::CareerRace {
                event: 175,
                intro: true
            })
        );
        assert_eq!(Request::parse("nonsense"), None);
        assert!(
            Request::parse("start=test_run\nprofile=9\n").is_some_and(|request| request
                == Request::TestRun {
                    profile: 4,
                    door: None
                })
        );
    }

    /// The run's counters ride after the request's lines, which still read
    /// back; a file without them, or a start without one, carries 0.
    #[test]
    fn the_runs_counters_ride_with_the_request() {
        let carried = Carried {
            stereo: 4,
            detune: 200,
            music: Some([0x7FF_FFC0, 3, 0x0FF_FFFF, u32::MAX, 0x1234_5678]),
            customize: Some((19, true, true)),
            cheats: [0x4_0011, 5, 200, 0],
            world_map: true,
            tuning: Some(std::array::from_fn(|profile| {
                std::array::from_fn(|at| (profile * 41 + at * 7) as u8)
            })),
            tuning_stored: Some(crate::savegame::NEUTRAL_TUNING),
            outrun_cooldown: Some((0xDEAD_BEEF, (-1234.567_8f32).to_bits())),
            card: 5,
            sms: [3, u32::MAX],
        };
        let request = Request::CareerRace {
            event: 175,
            intro: true,
        };
        let text = request.format() + &carried.format();
        assert_eq!(Request::parse(&text), Some(request));
        assert_eq!(Carried::parse(&text), carried);
        assert_eq!(Carried::parse(&request.format()), Carried::START);
        assert_eq!(Carried::parse("stereo_counter=x\n"), Carried::default());
        // A playlist line short of its five words carries none.
        assert_eq!(Carried::parse("music=1,2,3,4\n").music, None);
        // A cheats line short of its four words carries none.
        assert_eq!(Carried::parse("cheats=1,2,3\n").cheats, [0; 4]);
        // Tuning's profiles: five of 41 bytes each, or none.
        assert_eq!(Carried::parse("tuning=00,11\n").tuning, None);
        let line = format!(
            "tuning={}\n",
            profiles_text(&crate::savegame::NEUTRAL_TUNING)
        );
        assert_eq!(
            Carried::parse(&line).tuning,
            Some(crate::savegame::NEUTRAL_TUNING)
        );
        assert_eq!(Carried::parse(&line).tuning_stored, None);
        let short = format!("{}x\n", line.trim_end());
        assert_eq!(Carried::parse(&short).tuning, None);
        let long = format!("{},00\n", line.trim_end());
        assert_eq!(Carried::parse(&long).tuning, None);
        // The outrun's cooldown: its career's key and seconds, or none.
        assert_eq!(
            Carried::parse("outrun_cooldown=7,30\n").outrun_cooldown,
            Some((7, 30.0f32.to_bits()))
        );
        assert_eq!(Carried::parse("outrun_cooldown=7\n").outrun_cooldown, None);
        assert_eq!(Carried::parse("card=x\n").card, 0);
        assert_eq!(Carried::parse("sms=4\n").sms, [0; 2]);
        let mut reset = carried;
        reset.career_reset();
        assert_eq!(reset.outrun_cooldown, None);
    }
}
