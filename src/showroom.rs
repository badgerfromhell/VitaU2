//! The main menu's showroom (item 208): `UI_Main.fng` stands over
//! GarageMain's 3D scene, a car on the `SHOWROOM` platform.
//!
//! - **The screen.** The main menu is pushed with GarageMain under it
//!   (`0x555F10("UI_Main.fng", "GarageMain.fng")`, `0x4B93A0`), and
//!   UI_Main's constructor makes GarageMain when it is not there
//!   (`0x4DF140`, `0x555F50`). GarageMain stays under every front end
//!   screen after it: Options, the Profile Manager, EA Trax, Credits and
//!   the Quick Race screens leave it be (`UI_Trailers` alone takes it
//!   away, `0x4B8620`).
//! - **The set.** GarageMain's factory (`0x4EB130`, the screen table's row at
//!   `0x7F82D0`) builds it on platform 1 of the table at `0x7F60E8`,
//!   `SHOWROOM`, `FRONTEND/PLATFORMS/Showroom.BIN` (`0x4EA900`), with the
//!   front end's car `0x8371B0`; the car's lights are the set's
//!   (`0x48A2D0` with "SHOWROOM", `+0x904`). The crib swaps the platform for
//!   `CRIB01` and back (`0x4A7180`).
//! - **The car** ([`pick`]). UI_Main's constructor sets the session to 2
//!   (`0x4DF18B`) and fills `0x8371B0`: D-Day's preset `DDAY_PLAYER_CAR`
//!   (`0x637270`) while the career has no car of its own (`0x86347D`,
//!   `career_garage::has_own_car`), otherwise the session's car through
//!   `0x515D00`, which outside the career (session 1) is Quick Race's
//!   selected car `0x83AAB8` (`front_end_menu::Remembered::car`), not the
//!   career's car in use. Entering Quick Race's first screen shows the same
//!   car (`0x4EF280` while `0x836340` is 0).
//! - **Quick Race's car screen** ([`CarsAsk`], `UI_QRCarSelect`, `0x4F9D90`):
//!   the highlighted car is asked for at once on entry and on a category's
//!   change (`0x4E22E0`), and 0.3 s after the last step left or right
//!   (`0x4E2590` starts `+0xC4`, the frame message `0xC98356BA` asks at
//!   `0x4FCD1D`). Leaving it keeps the highlighted car (the destructor
//!   `0x4E20B0` restores the entry car only online).
//! - **The swap** (`0x4D8030`, `0x4D82D0`): the old car stays drawn while
//!   the new one loads, no placeholder (PC's `GarageMain.fng` has none of
//!   the blueprint's objects); a request during a load waits in one slot,
//!   the latest kept (`+0x2CD8`). A new model goes onto the next disc and
//!   the platform turns 120 degrees over 0.5 s (state 2), the same model is
//!   replaced in place (state 3).
//! - **The camera.** GarageMain's mover (`0x44CC30`) starts on the default
//!   view of class 0 (`0x7F608C`, `0x445500`) and takes the car's class's
//!   once the car is built (`0x4D82D0`, `0x4533B0`): the shops' default,
//!   `garage_views::DEFAULT`. Nothing turns the car by itself; after 300 s
//!   without input a tour of the class's seven Animate Camera views starts
//!   (`0x7F45D4`, `0x8363FC`).

use crate::quick_race_cars::PoolCar;
use crate::savegame::CarSave;

/// The set's name (`0x7F60E8` row 1, `FRONTEND\PLATFORMS\%s.BIN`).
pub const SET: &str = "Showroom";

/// The preset UI_Main lends the turntable before the career has a car.
pub const DDAY_PRESET: &str = "DDAY_PLAYER_CAR";

/// How long the Cars screen waits after a step before it asks for the
/// highlighted car: 0.3 s (`0x784268`) of the 4000 Hz clock.
pub const STEP_WAIT_TICKS: u32 = 1200;

/// What `0x4DF140` puts on the turntable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pick {
    /// D-Day's 350Z (`DDAY_PLAYER_CAR`): the career has no car of its own.
    DDay,
    /// Quick Race's selected car (`0x83AAB8`), by its handle.
    Selected(String),
    /// The career's car in use, by its garage slot: ours, for a selection
    /// that names no car of the pool, where the original's `0x503510`
    /// finds none and leaves the turntable's ride empty.
    Garage(usize),
}

impl Pick {
    /// The name the showroom knows it by, to tell an ask it already has.
    pub fn key(&self) -> String {
        match self {
            Pick::DDay => "dday".to_string(),
            Pick::Selected(handle) => handle.clone(),
            Pick::Garage(slot) => format!("career:{slot}"),
        }
    }
}

/// The main menu's car: D-Day's preset until the career has a car of its
/// own, then Quick Race's selection where the pool has it, else the car in
/// use (ours).
pub fn pick(own_car: bool, selected: &str, pool: &[PoolCar], in_use: Option<usize>) -> Pick {
    if !own_car {
        return Pick::DDay;
    }
    if selected_car(selected, pool).is_some() {
        return Pick::Selected(selected.to_string());
    }
    in_use.map_or(Pick::DDay, Pick::Garage)
}

/// The pool's car a handle names, with its files on the card.
pub fn selected_car<'a>(handle: &str, pool: &'a [PoolCar]) -> Option<&'a PoolCar> {
    pool.iter()
        .find(|car| !handle.is_empty() && car.handle == handle && car.files)
}

/// The car a pool handle stands for, as Quick Race's start builds it: a
/// career slot's car as the garage keeps it, a stock car with nothing
/// fitted.
pub fn car_of(
    handle: &str,
    pool: &[PoolCar],
    garage: &[CarSave],
    mine: &[Option<CarSave>],
) -> Option<CarSave> {
    let car = selected_car(handle, pool)?;
    match (car.slot, car.category) {
        (Some(slot), 2) => mine.get(slot)?.clone(),
        (Some(slot), _) => garage.get(slot).cloned(),
        (None, _) => Some(CarSave::stock(&car.name)),
    }
}

/// The Cars screen's asks for the showroom ([`CarsAsk::update`]).
#[derive(Clone, Debug, Default)]
pub struct CarsAsk {
    /// The category and handle last seen on the screen; `None` off it.
    seen: Option<(u32, String)>,
    /// The tick of the last step not yet asked for.
    stepped_at: Option<u32>,
}

impl CarsAsk {
    /// The handle to ask for this frame: on entering the screen and on a
    /// category's change at once (`0x4E22E0`), after a step once
    /// [`STEP_WAIT_TICKS`] have passed with no other (`0x4FCD1D`).
    pub fn update(
        &mut self,
        on_cars: bool,
        category: u32,
        handle: &str,
        now: u32,
    ) -> Option<String> {
        if !on_cars {
            *self = Self::default();
            return None;
        }
        match self.seen.as_mut() {
            Some((seen_category, seen)) if *seen_category == category => {
                if seen != handle {
                    *seen = handle.to_string();
                    self.stepped_at = Some(now);
                    return None;
                }
                let at = self.stepped_at?;
                (now.wrapping_sub(at) >= STEP_WAIT_TICKS).then(|| {
                    self.stepped_at = None;
                    handle.to_string()
                })
            }
            _ => {
                self.seen = Some((category, handle.to_string()));
                self.stepped_at = None;
                Some(handle.to_string())
            }
        }
    }
}

/// How long the platform turns between two models: 0.5 s (`0x784260`).
pub const SPIN_SECONDS: f32 = 0.5;

/// The platform's turn a step makes, degrees: RIGHT onto the next disc,
/// LEFT the one before (`0x78AF80`, `0x4D82D0` state 2).
pub const SPIN_DEGREES: f32 = 120.0;

/// The front end's idle tour (GarageMain, `0x4A5BD0`): after
/// [`IDLE_SECONDS`] without input (`0x7F45D4`, the clock `0x837AA0` reset
/// by any input or view) it sets `0x8363FC`, and every [`TOUR_HOLD`] after
/// the camera arrives (1200 frames, `0x7F45D0` at `0x7FB708`'s 60 Hz)
/// moves on to the next of the class's seven Animate Camera views (keys
/// `0x40302010` to `0x40302016`, records 42 to 48), each move ten seconds
/// at least (`garage_camera::TOUR_MOVE`). Any input ends it, back to the
/// default view (`0x453380`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct IdleTour {
    idle: f32,
    /// The view it holds, an index of [`TOUR_KEYS`]; `None` off.
    at: Option<usize>,
    held: f32,
}

pub const IDLE_SECONDS: f32 = 300.0;
pub const TOUR_HOLD: f32 = 20.0;
/// The Animate Camera views' slot keys, in the tour's order.
pub const TOUR_KEYS: [u32; 7] = [
    0x4030_2010,
    0x4030_2011,
    0x4030_2012,
    0x4030_2013,
    0x4030_2014,
    0x4030_2015,
    0x4030_2016,
];

impl IdleTour {
    /// An input: the tour ends, the clock starts again.
    pub fn input(&mut self) {
        *self = Self::default();
    }

    /// The frame's step, `arrived` the camera at its view; the tour's view
    /// to aim (an index of [`TOUR_KEYS`]), `None` for the default.
    pub fn step(&mut self, dt: f32, arrived: bool) -> Option<usize> {
        let dt = dt.max(0.0);
        match self.at {
            None => {
                self.idle += dt;
                if self.idle >= IDLE_SECONDS {
                    // Long arrived at the default: the first move at once.
                    self.at = Some(0);
                    self.held = 0.0;
                }
            }
            Some(at) if arrived => {
                self.held += dt;
                if self.held >= TOUR_HOLD {
                    self.at = Some((at + 1) % TOUR_KEYS.len());
                    self.held = 0.0;
                }
            }
            Some(_) => {}
        }
        self.at
    }

    pub fn touring(&self) -> bool {
        self.at.is_some()
    }
}

/// Which way a step from row `from` to `to` turns the platform, `true` for
/// RIGHT's: the crib's Car Select keeps the step's way (`0x4A7900`,
/// GarageMain's `+0x148`), while the car lot never writes it (`0x4AFFA0`),
/// so its cars all come round as RIGHT's do, the constructor's 0
/// (`0x4EACF3`).
pub fn browse_right(crib: bool, from: Option<usize>, to: usize) -> bool {
    !crib || from.is_none_or(|from| to >= from)
}

/// Where the three discs' cars stand at rest (`0x7F45AC`), the platform's
/// angle 0: disc 0 in front of the camera.
pub const DISC_SPOTS: [[f32; 2]; 3] = [[0.0, 5.4], [4.7, -2.7], [-4.7, -2.7]];

/// How high over its disc's place a padlock stands (`0x7F45A8`), metres.
pub const LOCK_HEIGHT: f32 = 0.15;

/// The platform (`0x8363F0`, GarageMain's state 2): its angle, degrees,
/// counter-clockwise about the set's origin, the disc in front at rest,
/// and the turn under way; and, for the crib's Car Select, what stands on
/// the discs (`0x4D82D0`'s state 3 with `+0x162` for an open slot, `+0x161`
/// for a locked one).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Platform {
    pub angle: f32,
    pub front: usize,
    turn: Option<Turn>,
    /// The disc the car stands on: the front one, the one before while a
    /// turn to an empty disc takes it away, none once it has (`+0xB64` 0).
    pub car: Option<usize>,
    /// The discs that show the padlock (`+0x58`, `+0x60`).
    pub locks: [bool; 3],
}

impl Default for Platform {
    fn default() -> Self {
        Self {
            angle: 0.0,
            front: 0,
            turn: None,
            car: Some(0),
            locks: [false; 3],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Turn {
    from: f32,
    to: f32,
    elapsed: f32,
    /// The disc in front before it, whose car leaves.
    from_disc: usize,
}

impl Platform {
    /// The disc a step brings round: RIGHT the next, LEFT the one before
    /// (`0x4D82D0`'s table `{1, 2, 0, 2, 0, 1}` by `+0x148`).
    pub fn next(front: usize, right: bool) -> usize {
        if right {
            (front + 1) % 3
        } else {
            (front + 2) % 3
        }
    }

    /// Starts a third of a turn bringing the next disc to the front with a
    /// car on it, and returns it: RIGHT counter-clockwise, LEFT clockwise.
    pub fn start(&mut self, right: bool) -> usize {
        let to_disc = Self::next(self.front, right);
        let to = self.angle + if right { SPIN_DEGREES } else { -SPIN_DEGREES };
        self.turn = Some(Turn {
            from: self.angle,
            to,
            elapsed: 0.0,
            from_disc: self.front,
        });
        self.front = to_disc;
        self.car = Some(to_disc);
        self.locks[to_disc] = false;
        to_disc
    }

    /// The same with no car on the next disc, `locked` the padlock: the car
    /// goes with its own disc, and is gone at the turn's end.
    pub fn start_empty(&mut self, right: bool, locked: bool) -> usize {
        let car = self.car;
        let to_disc = self.start(right);
        self.car = car;
        self.locks[to_disc] = locked;
        to_disc
    }

    /// Whether the front disc has no car: a car coming next turns in, even
    /// one of the same model (`+0x163`, `+0x164`).
    pub fn vacant(&self) -> bool {
        self.car != Some(self.front)
    }

    /// The Car Select left: the car on the disc in front, at once (ours; the
    /// crib's own car is the one in use).
    pub fn car_back(&mut self) {
        self.settle();
        self.car = Some(self.front);
        self.locks = [false; 3];
    }

    /// The turn over: what it took away is hidden, the car and the other
    /// disc's padlock.
    fn land(&mut self) {
        self.car = self.car.filter(|&disc| disc == self.front);
        for (disc, lock) in self.locks.iter_mut().enumerate() {
            *lock &= disc == self.front;
        }
    }

    /// The disc whose car is leaving while a turn runs.
    pub fn leaving(&self) -> Option<usize> {
        self.turn.map(|turn| turn.from_disc)
    }

    /// The turn's step, linear over [`SPIN_SECONDS`]; true the frame it
    /// ends (the old car then hidden, `+0xB64`).
    pub fn advance(&mut self, dt: f32) -> bool {
        let Some(turn) = self.turn.as_mut() else {
            return false;
        };
        turn.elapsed += dt.max(0.0);
        let f = (turn.elapsed / SPIN_SECONDS).min(1.0);
        self.angle = turn.from + (turn.to - turn.from) * f;
        if f < 1.0 {
            return false;
        }
        self.angle = turn.to.rem_euclid(360.0);
        self.turn = None;
        self.land();
        true
    }

    /// The turn under way ended at once: the front disc in front.
    pub fn settle(&mut self) {
        if let Some(turn) = self.turn.take() {
            self.angle = turn.to.rem_euclid(360.0);
            self.land();
        }
    }

    /// Where a car on `disc` stands in the set and how far the platform
    /// has turned it, radians: its spot turned by the angle, and the
    /// angle less the disc's own place (so the front disc's car faces the
    /// camera's view at rest).
    pub fn place(&self, disc: usize) -> ([f32; 2], f32) {
        let (sin, cos) = self.angle.to_radians().sin_cos();
        let [x, y] = DISC_SPOTS[disc % 3];
        let yaw = (self.angle - SPIN_DEGREES * (disc % 3) as f32).to_radians();
        ([cos * x - sin * y, sin * x + cos * y], yaw)
    }

    /// Where a point `p` of `disc`'s padlock stands in the set, the
    /// turntable at `heading` radians (`0x4A75F0` to `0x4A76E4`): turned by
    /// it, moved to the disc's place and turned with the platform, with no
    /// disc's own angle taken off as a car's is.
    pub fn lock_point(&self, disc: usize, heading: f32, p: [f32; 3]) -> [f32; 3] {
        let turn = |angle: f32, [x, y]: [f32; 2]| {
            let (sin, cos) = angle.sin_cos();
            [cos * x - sin * y, sin * x + cos * y]
        };
        let [x, y] = turn(heading, [p[0], p[1]]);
        let [disc_x, disc_y] = DISC_SPOTS[disc % 3];
        let [x, y] = turn(self.angle.to_radians(), [x + disc_x, y + disc_y]);
        [x, y, p[2] + LOCK_HEIGHT]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quick_race_cars;

    fn pool() -> Vec<PoolCar> {
        vec![
            quick_race_cars::career_car(0, Some(3), "MIATA", true),
            quick_race_cars::career_car(1, Some(9), "RX8", false),
            PoolCar {
                handle: "stock:GTO".to_string(),
                slot: None,
                name: "GTO".to_string(),
                ..quick_race_cars::career_car(9, Some(12), "GTO", true)
            },
        ]
    }

    /// No car of its own: D-Day's preset, whatever Quick Race chose.
    #[test]
    fn a_career_with_no_car_shows_d_day_s_preset() {
        assert_eq!(pick(false, "stock:GTO", &pool(), None), Pick::DDay);
    }

    /// With one: Quick Race's selection (`0x83AAB8`), not the car in use;
    /// a selection the pool lacks (or whose files are not on the card)
    /// takes the car in use, ours.
    #[test]
    fn a_career_with_a_car_shows_quick_race_s_selection() {
        let pool = pool();
        assert_eq!(
            pick(true, "stock:GTO", &pool, Some(1)),
            Pick::Selected("stock:GTO".to_string())
        );
        assert_eq!(pick(true, "career:1", &pool, Some(0)), Pick::Garage(0));
        assert_eq!(pick(true, "", &pool, Some(0)), Pick::Garage(0));
        assert_eq!(pick(true, "", &pool, None), Pick::DDay);
        assert_eq!(Pick::Garage(0).key(), "career:0");
    }

    #[test]
    fn a_handle_names_its_car() {
        let pool = pool();
        let garage = vec![CarSave::stock("MIATA")];
        assert_eq!(
            car_of("career:0", &pool, &garage, &[]),
            Some(CarSave::stock("MIATA"))
        );
        assert_eq!(
            car_of("stock:GTO", &pool, &garage, &[]),
            Some(CarSave::stock("GTO"))
        );
        assert_eq!(car_of("career:1", &pool, &garage, &[]), None);
        assert_eq!(car_of("stock:NONE", &pool, &garage, &[]), None);
    }

    /// At once on entry and on a category's change; a step waits 0.3 s
    /// after the last; leaving forgets, so the next entry asks at once.
    #[test]
    fn the_cars_screen_asks_as_the_original() {
        let mut ask = CarsAsk::default();
        assert_eq!(ask.update(false, 3, "a", 0), None);
        assert_eq!(ask.update(true, 3, "a", 10), Some("a".to_string()));
        assert_eq!(ask.update(true, 3, "a", 20), None);
        assert_eq!(ask.update(true, 3, "b", 100), None);
        assert_eq!(ask.update(true, 3, "c", 900), None);
        assert_eq!(ask.update(true, 3, "c", 900 + STEP_WAIT_TICKS - 1), None);
        assert_eq!(
            ask.update(true, 3, "c", 900 + STEP_WAIT_TICKS),
            Some("c".to_string())
        );
        assert_eq!(ask.update(true, 3, "c", 5000), None);
        assert_eq!(ask.update(true, 2, "d", 5001), Some("d".to_string()));
        assert_eq!(ask.update(false, 2, "d", 5002), None);
        assert_eq!(ask.update(true, 2, "d", 5003), Some("d".to_string()));
    }

    /// 300 s without input start the tour on the first view; each view is
    /// held 20 s after the camera arrives; an input ends it.
    #[test]
    fn the_idle_tour_waits_five_minutes() {
        let mut tour = IdleTour::default();
        assert_eq!(tour.step(299.0, true), None);
        assert_eq!(tour.step(1.0, true), Some(0));
        assert!(tour.touring());
        assert_eq!(tour.step(30.0, false), Some(0), "moving: no hold");
        assert_eq!(tour.step(19.0, true), Some(0));
        assert_eq!(tour.step(1.0, true), Some(1));
        for _ in 0..6 {
            tour.step(20.0, true);
        }
        assert_eq!(tour.step(0.0, true), Some(0), "round the seven");
        tour.input();
        assert_eq!(tour.step(1.0, true), None);
        // Every class has the seven views.
        for class in 0..2 {
            for key in TOUR_KEYS {
                assert!(crate::garage_views::SLOTS[class]
                    .iter()
                    .any(|view| view.slot == key));
            }
        }
    }

    /// The way a browse of the cars turns it.
    #[test]
    fn a_browse_turns_it_the_steps_way_in_the_crib_alone() {
        assert!(browse_right(true, None, 2));
        assert!(browse_right(true, Some(1), 2));
        assert!(!browse_right(true, Some(2), 1));
        assert!(browse_right(false, Some(2), 1), "the lot's one way");
    }

    /// The crib's Car Select over slots with no car (`0x4D82D0`, state 3).
    #[test]
    fn an_empty_slot_takes_the_car_away() {
        let mut platform = Platform::default();
        assert_eq!((platform.car, platform.vacant()), (Some(0), false));
        // An open slot: the car leaves on its own disc, gone at the end.
        assert_eq!(platform.start_empty(true, false), 1);
        assert_eq!((platform.car, platform.vacant()), (Some(0), true));
        assert!(!platform.advance(SPIN_SECONDS * 0.5));
        assert_eq!(platform.car, Some(0));
        assert!(platform.advance(SPIN_SECONDS));
        assert_eq!((platform.car, platform.locks), (None, [false; 3]));
        // A locked one after it, and another: the two padlocks both show
        // while the second comes round.
        platform.start_empty(true, true);
        platform.settle();
        assert_eq!((platform.car, platform.locks), (None, [false, false, true]));
        platform.start_empty(true, true);
        assert_eq!(platform.locks, [true, false, true]);
        platform.settle();
        assert_eq!(platform.locks, [true, false, false]);
        // A car comes round, the padlock going with its disc.
        assert_eq!(platform.start(false), 2);
        assert_eq!((platform.car, platform.vacant()), (Some(2), false));
        assert_eq!(platform.locks, [true, false, false]);
        platform.settle();
        assert_eq!((platform.car, platform.locks), (Some(2), [false; 3]));
    }

    /// Left on an empty slot, turning or at rest: the car stands in front.
    #[test]
    fn leaving_an_empty_slot_brings_the_car_back() {
        let mut platform = Platform::default();
        platform.start_empty(false, true);
        platform.advance(SPIN_SECONDS * 0.3);
        platform.car_back();
        assert_eq!((platform.front, platform.car), (2, Some(2)));
        assert_eq!((platform.leaving(), platform.locks), (None, [false; 3]));
        // The three places are filed to a decimal, so a third of a turn
        // brings one to within 2 cm of the first.
        let ([x, y], _) = platform.place(2);
        assert!(x.abs() < 0.02 && (y - 5.42).abs() < 0.01, "{x} {y}");
        platform.start_empty(true, false);
        platform.settle();
        platform.car_back();
        assert!(!platform.vacant());
    }

    /// The padlock stands on its disc, 0.15 m over the set's floor, turned
    /// by the turntable and the platform.
    #[test]
    fn a_padlock_stands_on_its_disc() {
        let mut platform = Platform::default();
        platform.start_empty(true, true);
        platform.settle();
        let foot = platform.lock_point(1, 0.7, [0.0; 3]);
        let ([x, y], _) = platform.place(1);
        assert!((foot[0] - x).abs() < 1e-4 && (foot[1] - y).abs() < 1e-4);
        assert_eq!(foot[2], LOCK_HEIGHT);
        let side = platform.lock_point(1, 0.7, [1.0, 0.0, 0.0]);
        let angle = (side[1] - foot[1]).atan2(side[0] - foot[0]);
        let want = 0.7 + 120f32.to_radians();
        assert!((angle - want).abs() < 1e-3, "{angle} {want}");
    }

    /// A turn cut short leaves its front disc in front.
    #[test]
    fn a_settled_platform_stands_at_rest() {
        let mut platform = Platform::default();
        platform.settle();
        assert_eq!(platform, Platform::default());
        for right in [true, false, false] {
            let disc = platform.start(right);
            platform.advance(0.1);
            platform.settle();
            assert_eq!((platform.front, platform.leaving()), (disc, None));
            let ([x, y], yaw) = platform.place(disc);
            assert!(x.abs() < 0.05 && (y - 5.4).abs() < 0.05, "{x} {y}");
            assert!(yaw.sin().abs() < 1e-3 && yaw.cos() > 0.99, "{yaw}");
        }
    }

    /// A step brings the next disc round a third of a turn in 0.5 s; at
    /// rest the front disc's car stands at disc 0's spot facing the view,
    /// the one leaving turned off a third, and the new front holds.
    #[test]
    fn the_platform_turns_a_disc_round() {
        assert_eq!([0, 1, 2].map(|d| Platform::next(d, true)), [1, 2, 0]);
        assert_eq!([0, 1, 2].map(|d| Platform::next(d, false)), [2, 0, 1]);
        // The table's spots are rounded (4.7, -2.7 at 5.42 m against 5.4):
        // a turned disc's car stands 2 cm off disc 0's, as the original's.
        let near =
            |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).abs() < 0.03 && (a[1] - b[1]).abs() < 0.03;
        let mut platform = Platform::default();
        let (spot, yaw) = platform.place(0);
        assert!(near(spot, DISC_SPOTS[0]) && yaw.abs() < 1e-6);
        assert_eq!(platform.start(true), 1);
        assert_eq!(platform.leaving(), Some(0));
        assert!(!platform.advance(0.25));
        assert!((platform.angle - 60.0).abs() < 1e-3);
        assert!(platform.advance(0.25));
        assert_eq!((platform.front, platform.leaving()), (1, None));
        let (spot, yaw) = platform.place(1);
        assert!(
            near(spot, DISC_SPOTS[0]) && yaw.abs() < 1e-5,
            "{spot:?} {yaw}"
        );
        let (spot, _) = platform.place(0);
        assert!(near(spot, [-4.7, -2.7]), "{spot:?}");
        // LEFT from disc 1 brings disc 0 back.
        assert_eq!(platform.start(false), 0);
        platform.advance(1.0);
        let (spot, yaw) = platform.place(0);
        assert!(
            near(spot, DISC_SPOTS[0]) && yaw.abs() < 1e-5,
            "{spot:?} {yaw}"
        );
    }

    /// `0x43DB50("DDAY_PLAYER_CAR")` is the preset's hash, `0xF7E19102`
    /// (N45), and GLOBALB's preset of that name is the 350Z.
    #[test]
    fn the_d_day_preset_is_the_350z() {
        assert_eq!(crate::car_materials::bstring_hash(DDAY_PRESET), 0xF7E1_9102);
        let Ok(globalb) = std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN") else {
            return;
        };
        let preset = crate::career_dday::preset(&globalb, 0xF7E1_9102).expect("the preset");
        assert_eq!(preset.model, "350Z");
    }

    /// The set's solids drawn and its textures found in its own packs,
    /// GLOBALB's and Bayview's `Y0`, as a shop's set finds them
    /// (`load_garage`): one, `0xD9CD6374`, is only in the streams' `Y0`
    /// (`tools/tpkfind.py`). Its lights are in `FrontB.lzc`.
    #[test]
    fn the_showroom_set_reads_with_bayview_s_y0() {
        const ROOT: &str = "../nfsu2";
        let (Ok(bytes), Ok(globalb), Ok(l4ra)) = (
            std::fs::read(format!("{ROOT}/FRONTEND/PLATFORMS/{SET}.BIN")),
            std::fs::read(format!("{ROOT}/GLOBAL/GLOBALB.BUN")),
            std::fs::read(format!("{ROOT}/TRACKS/L4RA.BUN")),
        ) else {
            return;
        };
        let globals = [globalb];
        let alone =
            crate::shop_set::ShopSet::parse(SET, &bytes, None, &globals, None).expect("the set");
        assert_eq!(alone.missing, vec![0xD9CD_6374]);
        let directory = crate::track_streamer::parse_track_streamer(&l4ra).expect("directory");
        let y0 = crate::region_cook::read_y0(&directory, &format!("{ROOT}/TRACKS/STREAML4RA.BUN"))
            .expect("Y0");
        let set = crate::shop_set::ShopSet::parse(SET, &bytes, None, &globals, Some(&y0))
            .expect("the set");
        assert_eq!(set.missing_textures, 0, "{:08X?}", set.missing);
        assert!(!set.triangles.is_empty() && !set.floor_triangles.is_empty());
        // The orange lamps behind the car blink, 4 frames at 10 a second, and
        // no other set has a texture that moves (the platforms' files).
        assert_eq!(set.flipbooks.len(), 1);
        let light = &set.flipbooks[0];
        assert_eq!(light.animation.name, "SFX_BLINKORANGELIGHT");
        assert_eq!((light.frames.len(), light.animation.fps), (4, 10.0));
        assert_eq!(
            [0, 5, 6, 12, 18, 24].map(|ticks| light.animation.phase_at_ticks(ticks)),
            [0, 0, 1, 2, 3, 0]
        );
        let faces = set
            .triangles
            .iter()
            .filter(|face| face.texture == Some(light.slot))
            .count();
        assert!(faces > 0);
        for file in std::fs::read_dir(format!("{ROOT}/FRONTEND/PLATFORMS")).expect("the sets") {
            let path = file.expect("a set").path();
            let moving = std::fs::read(&path)
                .map(|bytes| crate::texture_anim::parse(&bytes).len())
                .unwrap_or(0);
            let own = path.file_stem().is_some_and(|name| name == SET);
            assert_eq!(moving, usize::from(own), "{}", path.display());
        }
        let Some(frontb) = std::fs::read(format!("{ROOT}/FRONTEND/FrontB.lzc"))
            .ok()
            .and_then(|raw| gizmo_nfs::compression::decompress(&raw).ok())
        else {
            return;
        };
        let table = crate::shop_set::set_lights(&frontb);
        assert!(crate::shop_set::lights_for(&table, SET).is_some());
    }
}
