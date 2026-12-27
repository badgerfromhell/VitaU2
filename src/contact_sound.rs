//! The sounds of the car's contacts (research note N82,
//! `tools/research-next/N82_HANDOVER.md` and its packets): which hit pattern
//! a contact plays, how hard, and how long it lives, from the original's
//! contact controls.
//!
//! **The original's**:
//! - A contact event (`0x5A9B10`, its pair's record) sums each impulse's
//!   length (`+0x60`, `0x5A9620`), keeps the slide along the contact
//!   (`+0x40`: the friction's tangent speed, `0x5AF5F1`), and lives while its
//!   last contact is under 0.3 s old (`0x592BD0`).
//! - Its control is one of three classes (`0x459680`, `0x481CD0`): any
//!   smokeable in the pair a prop (2); else both a car, cars (1); else the
//!   world (0).
//! - Its request (`+0x124`, the control's virtual `+0x28`): the world's by
//!   the contact's normal against the car (`0x46AA20`, [`world_request`]),
//!   two cars' crash or swipe (`0x46A770`, [`cars_request`]), a prop's 7
//!   with a car in the pair, else 8 (`0x4598B0`, `0x459600`'s bit 4).
//! - Its strength (`+0x50`, `0x479A20`, `0x47A550`): the summed impulse
//!   (a prop's times its inverse mass, the CRigid's `+0x168`, `0x59B940`)
//!   over 3 times the request's scale (`0x7884F4`), 0 to 1, times 127,
//!   truncated ([`strength`]).
//! - Its pattern (the control's virtual `+0x4C`): the world's by its
//!   request's counter and the strength's tier (`0x47A770`), the cars' the
//!   same (`0x47A610`), a prop's by its material's category (`0x479B40`,
//!   the model's `+0xDC` against the 19 names at `0x7FC808`, `0x5B0E30`).
//! - The world's and the cars' hit when the slide is past the fader's
//!   floor (`0x469DE0`, `0x459890`); a prop's when a player's car is in the
//!   pair or its strength is 10 or more (`0x46A670`), never again
//!   (`0x404800`). One hit an event; the world's alone then scrapes while
//!   it lives (`0x46A460`, `FX_Scrape`), its IN4 the slide on 0 to 40
//!   ([`pitch`], `0x479AD0`). The cars' share its control (`0x481F10`) and
//!   play their hit, but class 1 returns at `0x46A4E7` before the scrape's
//!   start (`0x46A52C`, the virtual `+0x2C`, `0x4596E0`), and nothing makes
//!   it later (`0x459770` only feeds one made); a prop's control
//!   (`0x47A960`, vtable `0x78BB08`) never runs `0x481F10`.
//! - The hits asked for in a frame start together (`0x481BD0`,
//!   `0x481850`): while they and the patterns still playing (`+0x132`) are
//!   five or fewer (`0x7ECBC8`) every one, else only those that take the
//!   place of one playing ([`mix_wiring::schedule`]): a player's car's in
//!   its pair before one without, then the nearest to a player. One that
//!   found no place asks again at its contact's next impulse.
//! - A hit takes the first free of the six collision receivers (`0x464350`,
//!   `0x46A540`) and keeps it while the event lives and past it while its
//!   pattern plays (`0x481C6A`); with none free it plays nothing. The
//!   receiver's object hears it on its first update (`0x461B60`: the
//!   strength times 255, the trigger by the kind, the level by the distance
//!   to the nearest player), at the place the contact was when it started.
//! - A loose prop's contacts with the ground, a wall and another prop are
//!   events too, request 8 ([`Pair::Loose`]): the strength of the first
//!   impulse alone (`0x46A1F0`), heard from 10, about 0.6 m/s off the
//!   prop, and not over a pattern the same prop still plays (`0x46A670`).
//!   So a heap at rest is quiet, and a barrel rolling is one event.
//! - Nothing further than 100 m from a player asks for a hit (`0x5A98BB`,
//!   `0x7A1828`), and an event made while ten or more hits wait has no
//!   control (`0x481D4B`): it stays silent.
//! - Every car's contacts are events, with no test of who drives (S13 step
//!   5 Task 4: `0x5AE220`, `0x5A9B10`, `0x5AF0E0`): the world's and two
//!   cars' heard by the slide alone, a prop's with no player in its pair
//!   from strength 10; the six receivers shared by them all, first free;
//!   each car's world event its own scrape. Traffic's are among them: a
//!   traffic car is a car (type 0, `0x604260`), so its pairs with cars are
//!   class 1, its world events class 0 and its props class 2.
//!   Each event is its car's and its pair's ([`Contact::car`]), its
//!   request by that car's pose.
//!
//! **Ours**: unwired (the mix maps off), a contact with no player in its
//! pair is not heard, as the racers' other sounds have no level without the
//! maps (wired, the receiver's level by the nearest player silences one 40 m
//! off); more hits than places left take those first, by the same ranking,
//! and only a pattern still playing gives its place up (the original looks
//! at its silent controls too and counts a pattern less for each it passes,
//! so that six at once with none playing start fewer than five, and its
//! count drifts); one event for all of the ground, or of the walls, that a
//! prop meets (the original's is a polygon's); the strength's raise by 60
//! when the car's player reads state 6 (`0x47A781`, not traced) not made;
//! the event's pattern started the frame after its hit, once the mix has
//! heard the receiver (as the wooshes'); a scrape's fade on release left to
//! its bank.
//!
//! [`mix_wiring::schedule`]: crate::mix_wiring::schedule

use crate::mix_wiring::{collision_bind, ranked, schedule};
use crate::props::Against;
use crate::sound_tables::{COLLISION_BASES, COLLISION_CURVE};

/// `0x7884F4`: each request's scale, 0 to 8.
pub const REQUEST_SCALES: [f32; 9] = [18.0, 2.5, 15.0, 1.0, 20.0, 8.0, 1.0, 2.5, 2.5];
/// `0x7884B0`, `0x7884D0`: the strength faders' top input, before the scale.
pub const STRENGTH_TOP: f32 = 3.0;
/// `0x78B104`.
pub const STRENGTH_FULL: f32 = 127.0;
/// `0x7884BC`, `0x7884C0`: a prop's slide fader; `0x7884DC`, `0x7884E0`
/// the others'.
pub const PROP_SLIDE: (f32, f32) = (5.0, 15.0);
pub const OTHER_SLIDE: (f32, f32) = (0.0, 40.0);
/// `0x46A670`: a prop with no player in its pair is heard from here.
pub const PROP_ADMISSION: i32 = 10;
/// `0x78BB00`, `0x78BB04`: the curve's index per strength, and the world's
/// and the cars' tier scale.
pub const CURVE_STEP: f32 = 0.15625;
pub const TIER_SCALE: f32 = -4.0;
/// `0x78A7D4`: the world's and the cars' 45 degrees; `0x78A7D8` the world's
/// lying car; `0x7850EC` the cars' swipe.
pub const STEEP: f32 = f32::from_bits(0x3F34_FDF4);
pub const LYING: f32 = -0.1;
pub const SWIPE: f32 = 0.8;
/// `0x592BD0`: an event lives while its last contact is under this old.
pub const LIFE: f32 = 0.3;
/// `0x7ECBC8`: patterns playing at once.
pub const BUDGET: usize = 5;
/// `0x481D4B`: with this many hits waiting a new event has no control.
const WAITING_MOST: usize = 10;
/// `0x7A1828`: past this many metres from a player a contact asks for none.
pub const REACH: f32 = 100.0;
/// Seconds a pattern may play on after its contact's end before it is taken
/// as over: ours, for a caller that never says so ([`ContactSounds::
/// finished`]); the longest is under three.
const PATTERN_MOST: f32 = 10.0;
/// The collision receivers (`0x48576F`'s family 5).
pub const RECEIVERS: usize = 6;
/// `0x461CC8`: the collision object's trigger by the kind; 3 none.
pub const TRIGGER: [u8; 9] = [0, 0, 3, 3, 1, 1, 3, 2, 2];

/// `0x46AE20`: the category whose first hit also splashes, `WATER_DRUM`.
pub const SPLASH_CATEGORY: usize = 5;
/// `0x788494..0x7884A0`: the splash's share of its level by the car's miles
/// an hour, 16,002 at 15 and under to 32,767 at 60 (`0x48202F`'s fader), and
/// `0x78426C`, a metre a second in them.
const SPLASH_SHARE: (f32, f32) = (16_002.0, 32_767.0);
const SPLASH_MPH: (f32, f32) = (15.0, 60.0);
const MPH: f32 = 2.237;

/// `0x7FC808`: the 19 collision materials' names' hashes, by category.
pub const MATERIALS: [u32; 19] = [
    0x001A_076F, // NONE
    0x4184_5B31, // GARBAGE_BAG
    0x964E_2870, // SHOPPING_CART
    0xF552_61B2, // METAL_FENCE
    0x8965_C322, // TRAFFIC_CONE
    0x7904_5559, // WATER_DRUM
    0x1F55_6CFA, // OIL_DRUM
    0x572C_AE67, // PARKING_METER
    0x9347_D027, // ROAD_SIGN_METAL
    0x6955_662D, // ROAD_SIGN_WOOD
    0x85B7_2E02, // MARKET_STALL
    0x0593_72F7, // SANDWICH_BOARD
    0xC8ED_76AA, // SAW_HORSE
    0xF641_CD2A, // METAL_SMALL
    0x9271_8DC3, // METAL_BIG
    0xFACC_5741, // WOODBOX
    0x56EA_C253, // TRASHCAN
    0x02DA_6F79, // GLASS
    0x028F_DAA6, // CHAIR
];

fn d(x: f32) -> f64 {
    f64::from(x)
}

/// `0x75BED4`: the x87's store to an integer, truncating.
fn trunc(x: f64) -> i32 {
    x as i32
}

/// `0x5B0E30`: a model's material hash as its category, the first name it
/// matches, else 0.
pub fn category(material: u32) -> usize {
    MATERIALS
        .iter()
        .position(|&hash| hash == material)
        .unwrap_or(0)
}

/// `0x4599E0` on the splash's fader (`0x82BCD0`): its share of the level,
/// of 32,768, for a car at `speed` metres a second when the contact began
/// (`+0x11C`).
pub fn splash_share(speed: f32) -> i32 {
    let mph = d(speed) * d(MPH);
    let (low, high) = SPLASH_MPH;
    let ratio = ((mph - d(low)) / (d(high) - d(low))).clamp(0.0, 1.0);
    let (from, to) = SPLASH_SHARE;
    trunc((d(to) - d(from)) * ratio + d(from))
}

/// A control's class (`0x459680`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    World = 0,
    Cars = 1,
    Prop = 2,
}

/// A car as the controls read it: its place (`+0x60`), its forward row
/// (`+0x90`) and its up row's height (`+0xB8`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub position: [f32; 3],
    pub forward: [f32; 3],
    pub up_z: f32,
}

impl Pose {
    /// A pose from the port's angles: the forward row at `heading` and
    /// `pitch`, the up row's height `cos pitch cos roll`.
    pub fn from_angles(position: [f32; 3], heading: f32, pitch: f32, roll: f32) -> Pose {
        let (sin_h, cos_h) = heading.sin_cos();
        let (sin_p, cos_p) = pitch.sin_cos();
        Pose {
            position,
            forward: [cos_h * cos_p, sin_h * cos_p, sin_p],
            up_z: cos_p * roll.cos(),
        }
    }

    /// A pose from a rotation in the original's column-major lanes (the
    /// forward axis in 0 to 2, the up axis in 8 to 10), as the controls read
    /// the car's matrix.
    pub fn from_rotation(position: [f32; 3], rotation: &[f32; 16]) -> Pose {
        Pose {
            position,
            forward: [rotation[0], rotation[1], rotation[2]],
            up_z: rotation[10],
        }
    }
}

/// A car by the runtime's own key (ours): the player 0, a racer its slot
/// (1 on), traffic car k `TRAFFIC + k`.
pub type CarKey = u32;
/// The player's car.
pub const PLAYER: CarKey = 0;
/// No car in the pair: a loose prop's own contact ([`Pair::Loose`]).
pub const NO_CAR: CarKey = u32::MAX;
/// Traffic's keys, from here.
pub const TRAFFIC: CarKey = 0x1_0000;

/// Traffic car `index`'s key.
pub fn traffic(index: usize) -> CarKey {
    TRAFFIC | index as u32
}

/// The traffic car a key names.
pub fn traffic_index(car: CarKey) -> Option<usize> {
    (TRAFFIC..=TRAFFIC + 0xFFFF)
        .contains(&car)
        .then(|| (car - TRAFFIC) as usize)
}

/// A key for the runlog.
pub fn key_name(car: CarKey) -> String {
    match (car, traffic_index(car)) {
        (PLAYER, _) => "player".to_string(),
        (NO_CAR, _) => "none".to_string(),
        (_, Some(k)) => format!("traffic {k}"),
        _ => format!("racer {car}"),
    }
}

/// `0x43CF10`: a vector's unit, `(1, 0, 0)` for none.
fn unit(v: [f32; 3]) -> [f32; 3] {
    let length = (d(v[0]) * d(v[0]) + d(v[1]) * d(v[1]) + d(v[2]) * d(v[2])).sqrt();
    if length > 0.0 {
        [
            (d(v[0]) / length) as f32,
            (d(v[1]) / length) as f32,
            (d(v[2]) / length) as f32,
        ]
    } else {
        [1.0, 0.0, 0.0]
    }
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f64 {
    d(a[0]) * d(b[0]) + d(a[1]) * d(b[1]) + d(a[2]) * d(b[2])
}

/// `0x46AA20`: the world's request by the contact's `normal` (the event's
/// `+0x70`) and the car. Against a wall (the normal within 45 degrees of
/// level) 4 when the car's forward row meets the normal within 45 degrees,
/// else 5; against a floor or a roof 2 with the car lying (its up row's
/// height under 0.1), 3 upright (past the sine of 45 degrees), else 4. No
/// car, 4. Every comparison strict, as the x87's `fcomp` and `test ah,
/// 0x41`; the research packet had the two branches the other way round.
pub fn world_request(normal: [f32; 3], car: Option<&Pose>) -> i32 {
    let Some(car) = car else {
        return 4;
    };
    let n = unit(normal);
    if d(n[2]).abs() <= d(STEEP) {
        // The forward row against the raw normal (`+0x40`, `0x46A20F`).
        if dot(car.forward, normal).abs() > d(STEEP) {
            4
        } else {
            5
        }
    } else if -d(car.up_z) > d(LYING) {
        2
    } else if d(car.up_z) > d(STEEP) {
        3
    } else {
        4
    }
}

/// `0x46A770`: two cars' request at their contact's first `point`
/// (`+0x30`, the event's `+0x20`): 1, a swipe, when their level forward
/// rows lie within 45 degrees of each other either way and the point lies
/// off either car's own line by more than `acos 0.8`; else 0, a crash.
pub fn cars_request(a: &Pose, b: &Pose, point: [f32; 3]) -> i32 {
    let fa = unit([a.forward[0], a.forward[1], 0.0]);
    let fb = unit([b.forward[0], b.forward[1], 0.0]);
    if dot(fa, fb).abs() <= d(STEEP) {
        return 0;
    }
    let off = |car: &Pose| {
        let forward = unit(car.forward);
        let to = unit([
            point[0] - car.position[0],
            point[1] - car.position[1],
            point[2] - car.position[2],
        ]);
        dot(forward, to).abs() <= d(SWIPE)
    };
    i32::from(off(a) || off(b))
}

/// `0x4598B0`: a prop's request, 7 with a car in the pair (`0x459600`'s
/// bit 4), else 8.
pub fn prop_request(car_in_pair: bool) -> i32 {
    if car_in_pair {
        7
    } else {
        8
    }
}

/// `0x4599E0` on the strength fader: `quantity` over 3 times the
/// request's scale, held to 0 to 1, times 127 and truncated.
pub fn strength(quantity: f32, request: i32) -> i32 {
    let scale = REQUEST_SCALES
        .get(request.max(0) as usize)
        .copied()
        .unwrap_or(1.0);
    let top = (d(STRENGTH_TOP) * d(scale)) as f32;
    let ratio = (d(quantity) / d(top)).clamp(0.0, 1.0);
    trunc(ratio * d(STRENGTH_FULL))
}

/// `0x479AD0`: the slide on its fader, 0 to 127 (`source +0x54`, the
/// scrape's IN4).
pub fn pitch(slide: f32, prop: bool) -> i32 {
    let (low, high) = if prop { PROP_SLIDE } else { OTHER_SLIDE };
    let ratio = ((d(slide) - d(low)) / (d(high) - d(low))).clamp(0.0, 1.0);
    trunc(ratio * d(STRENGTH_FULL))
}

/// The curve's tier at `strength`, by `scale`.
fn tier(strength: i32, scale: f32) -> i32 {
    let index = trunc(d(strength as f32 * CURVE_STEP)).clamp(0, 19) as usize;
    trunc(d(COLLISION_CURVE[index]) * d(scale))
}

/// The selectors' rotating counters (`0x82CBD8` to `0x82CBEC`, and one a
/// category for the props).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selectors {
    /// `0x82CBE8` (requests 2 and 6), `0x82CBEC` (3), `0x82CBE0` (4),
    /// `0x82CBE4` (5), in that order.
    pub world: [i32; 4],
    /// `0x82CBD8` (0), `0x82CBDC` (1).
    pub cars: [i32; 2],
    pub props: [u32; 18],
}

/// The signed remainder (`and 0x80000003`, `jns`).
fn rem(value: i32, by: i32) -> i32 {
    value.wrapping_rem(by)
}

impl Selectors {
    /// `0x47A770`: the world's pattern by its request.
    pub fn world(&mut self, request: i32, strength: i32) -> usize {
        let slot = match request {
            2 | 6 => 0,
            3 => 1,
            4 => 2,
            5 => 3,
            _ => return 0x26,
        };
        let t = tier(strength, TIER_SCALE);
        let c = self.world[slot];
        self.world[slot] = c.wrapping_add(1);
        let ordinal = match request {
            2 | 6 => rem(c, 2) + 2 * (35 - t),
            3 => rem(c, 4) - 4 * t + 0x4E,
            4 => rem(c, 4) - 4 * t + 0x26,
            _ => rem(c, 4) - 4 * t + 0x36,
        };
        ordinal.max(0) as usize
    }

    /// `0x47A610`: the cars' pattern, a crash's from 6, a swipe's from 22;
    /// any other request pattern 0.
    pub fn cars(&mut self, request: i32, strength: i32) -> usize {
        let (slot, base) = match request {
            0 => (0, 6),
            1 => (1, 0x16),
            _ => return 0,
        };
        let t = tier(strength, TIER_SCALE);
        let c = self.cars[slot];
        self.cars[slot] = c.wrapping_add(1);
        (rem(c, 4) - 4 * t + base).max(0) as usize
    }

    /// `0x479B40`: a prop's pattern by its category (one out of 1 to 18 is
    /// 2's), request 7 from the category's first with tier `-2 x curve`,
    /// request 8 six on with `-3 x curve`, each category its counter.
    pub fn prop(&mut self, request: i32, category: usize, strength: i32) -> usize {
        let category = if (1..=18).contains(&category) {
            category
        } else {
            2
        };
        let mut base = i32::from(COLLISION_BASES[category - 1]);
        let scale = if request == 8 {
            base += 6;
            -3.0
        } else {
            -2.0
        };
        let t = tier(strength, scale);
        let counter = &mut self.props[category - 1];
        let ordinal = (base + (*counter % 3) as i32 - 3 * t).max(0) as usize;
        *counter = *counter % 3 + 1;
        ordinal
    }
}

/// Which pair an event is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pair {
    World,
    Prop {
        record: usize,
        prop: usize,
    },
    /// Another car, by the runtime's own key.
    Car(u32),
    /// A loose prop and what is no car.
    Loose {
        record: usize,
        prop: usize,
        against: Against,
    },
}

impl Pair {
    pub fn class(self) -> Class {
        match self {
            Pair::World => Class::World,
            Pair::Car(_) => Class::Cars,
            Pair::Prop { .. } | Pair::Loose { .. } => Class::Prop,
        }
    }

    /// `0x592D80`: the pair's prop, the first of two.
    pub fn prop(self) -> Option<(usize, usize)> {
        match self {
            Pair::Prop { record, prop } | Pair::Loose { record, prop, .. } => Some((record, prop)),
            Pair::World | Pair::Car(_) => None,
        }
    }
}

/// One step's contact of a car.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Contact {
    /// The car whose contact it is, and where it stands: the world's
    /// request reads it against the normal (`0x46AA20`), two cars' this one
    /// against [`Self::other`] (`0x46A770`).
    pub car: CarKey,
    pub pose: Pose,
    /// A human car in the pair (`0x592D00`'s flag 1: a car whose `+0x18`,
    /// its player, is set), the player's.
    pub human: bool,
    pub pair: Pair,
    /// The impulse's length this step, tonne metres a second (the event's
    /// `+0x60` addend); a prop's already times its inverse mass, metres a
    /// second.
    pub quantity: f32,
    /// The slide along the contact, metres a second (`+0x40`).
    pub slide: f32,
    /// The impulse's direction or the contact's normal (`+0x70`).
    pub normal: [f32; 3],
    pub point: [f32; 3],
    /// A prop's model's material hash (`+0xDC`).
    pub material: u32,
    /// The surface the contact's other body gives (`0x592C10`'s two
    /// sides, a car 28; `car_surface`): what its collision effects are
    /// (`collision_fx`, `0x5A9620`); 0 for none.
    pub surface: u8,
    /// The faster body's velocity, which a scrape's effects take
    /// (`0x5A9620`'s virtual `+0xC`).
    pub velocity: [f32; 3],
    /// The other car, for a pair of cars.
    pub other: Option<Pose>,
}

impl Contact {
    /// A loose prop's with the ground, a wall or another prop.
    pub fn of_loose(touch: &crate::props::Touch) -> Contact {
        Contact {
            car: NO_CAR,
            pose: Pose {
                position: touch.point,
                forward: [1.0, 0.0, 0.0],
                up_z: 1.0,
            },
            human: false,
            pair: Pair::Loose {
                record: touch.record,
                prop: touch.prop,
                against: touch.against,
            },
            quantity: touch.change,
            slide: touch.slide,
            normal: touch.normal,
            point: touch.point,
            material: touch.material,
            surface: 0,
            velocity: [0.0; 3],
            other: None,
        }
    }
}

/// A hit to play: its pattern in list 0 and what the collision object
/// reads of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    /// Its control's, for [`ContactSounds::sounding`] and its like.
    pub id: u32,
    pub car: CarKey,
    pub pair: Pair,
    pub class: Class,
    /// The request (`+0x124`), the collision object's kind.
    pub kind: i32,
    pub strength: i32,
    pub ordinal: usize,
    pub receiver: Option<usize>,
    pub point: [f32; 3],
    /// A water barrel's splash with it (`0x46AE00`, category 5), its share
    /// of the level ([`splash_share`]); once a body, which the caller keeps
    /// (`props::PropWorld::take_splash`).
    pub splash: Option<i32>,
}

/// What a bound receiver's source shows the mix (`0x461B60`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Source {
    /// The object's `+0xBC`: not yet heard since bound.
    pub first: bool,
    /// `+0x132`: its pattern not yet finished.
    pub new_hit: bool,
    pub strength: i32,
    pub kind: i32,
    /// The collision's place (`+0xF0`).
    pub point: [f32; 3],
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    /// No hit yet: a world's or cars' event with no slide so far, a prop's
    /// whose last pattern still plays, one that found no place.
    Waiting,
    /// Hit, its pattern waiting for the mix.
    Queued(Hit),
    /// Its pattern playing (`+0x132`).
    Playing(Hit),
    /// Its pattern over, or stopped for another's.
    Over(Hit),
    /// A prop refused (`0x46A670`), or no receiver for it: silent for its
    /// life.
    Refused,
}

impl State {
    /// `+0x132`.
    fn sounding(&self) -> bool {
        matches!(self, State::Queued(_) | State::Playing(_))
    }

    fn hit(&self) -> Option<&Hit> {
        match self {
            State::Queued(hit) | State::Playing(hit) | State::Over(hit) => Some(hit),
            State::Waiting | State::Refused => None,
        }
    }
}

/// One scrape (`FX_Scrape`, `0x46A460` -> `0x4596E0`): a world's event
/// that has hit, while it lives, one each.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scrape {
    /// Its event: the car's and the pair's.
    pub car: CarKey,
    pub pair: Pair,
    /// The receiver its hit holds, whose channel 9 is its level and pan.
    pub receiver: Option<usize>,
    /// The slide along the contact, metres a second.
    pub slide: f32,
    /// Its IN4 ([`pitch`], `0x479AD0`).
    pub pitch: i32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Event {
    id: u32,
    car: CarKey,
    pose: Pose,
    human: bool,
    pair: Pair,
    first_point: [f32; 3],
    point: [f32; 3],
    normal: [f32; 3],
    quantity: f32,
    slide: f32,
    material: u32,
    /// The car's speed when it began (`+0x11C`, read once by `0x46A1F0`).
    speed: f32,
    other: Option<Pose>,
    begun: u32,
    last_tick: u32,
    state: State,
    first: bool,
    /// Its request and strength as it first asked (`0x46A1F0`), and how far
    /// from the player it began then (`+0xA8`).
    asked: Option<(i32, i32, f32)>,
    receiver: Option<usize>,
    /// The world's, scraping since it first asked (`+0x134`).
    scraping: bool,
    /// Let go (`0x46A1A0`): its last contact 0.3 s old, or no receiver.
    over: bool,
}

/// Every car's contact events and the collision receivers they share.
#[derive(Clone, Debug, Default)]
pub struct ContactSounds {
    events: Vec<Event>,
    pub selectors: Selectors,
    receivers: [bool; RECEIVERS],
    /// Where the player's car is (`0x5F1160`, the nearest human's).
    pub player: [f32; 3],
    /// Hits refused for want of a receiver or a place, and props refused,
    /// since the last [`Self::take_counts`].
    refused: u32,
    made: u32,
    /// The hits asked for this step, by their events: kept for its room.
    waiting: Vec<usize>,
}

/// Seconds as the contact clock's 4 kHz ticks are compared (`0x592BD0`).
fn retained(last_tick: u32, now: u32) -> bool {
    let age = now.wrapping_sub(last_tick) as i32;
    f64::from(age) * d(crate::car_contact::TICK) < d(LIFE)
}

impl ContactSounds {
    /// One step at `now` (4 kHz ticks): every contact into its event (one a
    /// car and pair), the hits they ask for decided by their own car's pose
    /// and started as the original's scheduler has it, old events ended.
    /// Wired, a hit takes the first free of the receivers all share and waits
    /// for the mix to hear it; unwired it is returned at once, and a contact
    /// with no player in its pair is dropped (ours, the module's note).
    pub fn step(&mut self, now: u32, contacts: &[Contact], wired: bool) -> Vec<Hit> {
        for contact in contacts.iter().filter(|c| wired || c.human) {
            let live = self.events.iter_mut().find(|e| {
                e.car == contact.car && e.pair == contact.pair && retained(e.last_tick, now)
            });
            match live {
                Some(event) => {
                    // A prop's strength is its first contact's.
                    if event.pair.class() != Class::Prop || event.begun == now {
                        event.quantity = (d(event.quantity) + d(contact.quantity)) as f32;
                    }
                    event.slide = contact.slide;
                    event.point = contact.point;
                    event.normal = contact.normal;
                    event.pose = contact.pose;
                    event.last_tick = now;
                    if contact.other.is_some() {
                        event.other = contact.other;
                    }
                }
                None => {
                    self.made = self.made.wrapping_add(1);
                    self.events.push(Event {
                        id: self.made,
                        car: contact.car,
                        pose: contact.pose,
                        human: contact.human,
                        pair: contact.pair,
                        first_point: contact.point,
                        point: contact.point,
                        normal: contact.normal,
                        quantity: contact.quantity,
                        slide: contact.slide,
                        material: contact.material,
                        speed: dot(contact.velocity, contact.velocity).sqrt() as f32,
                        other: contact.other,
                        begun: now,
                        last_tick: now,
                        state: State::Waiting,
                        first: false,
                        asked: None,
                        receiver: None,
                        scraping: false,
                        over: false,
                    });
                }
            }
        }
        let mut waiting = std::mem::take(&mut self.waiting);
        waiting.clear();
        for index in 0..self.events.len() {
            if self.events[index].state == State::Waiting && self.events[index].last_tick == now {
                if self.events[index].begun == now && waiting.len() >= WAITING_MOST {
                    self.refuse(index);
                } else if self.asks(index) {
                    waiting.push(index);
                }
            }
        }
        let mut out = Vec::new();
        self.start(&waiting, wired, &mut out);
        self.waiting = waiting;
        // Ended: their receivers free once their patterns are over too.
        let receivers = &mut self.receivers;
        self.events.retain_mut(|event| {
            let live = retained(event.last_tick, now);
            event.over |= !live;
            let age = f64::from(now.wrapping_sub(event.last_tick) as i32);
            let keep = live
                || event.state.sounding() && age * d(crate::car_contact::TICK) < d(PATTERN_MOST);
            if let Some(r) = event.receiver.filter(|_| !keep) {
                receivers[r] = false;
            }
            keep
        });
        out
    }

    fn refuse(&mut self, index: usize) {
        self.events[index].state = State::Refused;
        self.refused += 1;
    }

    /// `0x5A98BB`, `0x4797B0`: whether a waiting event asks for a hit now,
    /// its request and strength those of the first time.
    fn asks(&mut self, index: usize) -> bool {
        let event = self.events[index];
        let class = event.pair.class();
        if class != Class::Prop && event.slide <= OTHER_SLIDE.0 {
            return false;
        }
        let (_, strength, _) = match event.asked {
            Some(asked) => asked,
            None => {
                let to: [f32; 3] = std::array::from_fn(|k| event.first_point[k] - self.player[k]);
                let away = dot(to, to).sqrt() as f32;
                if away >= REACH {
                    return false;
                }
                let kind = match class {
                    Class::World => world_request(event.normal, Some(&event.pose)),
                    Class::Cars => event.other.map_or(0, |other| {
                        cars_request(&event.pose, &other, event.first_point)
                    }),
                    // A car in the pair, any car's (`0x459600`'s bit 4,
                    // `0x592C90`): request 7.
                    Class::Prop => prop_request(event.car != NO_CAR),
                };
                let asked = (kind, strength(event.quantity, kind), away);
                self.events[index].asked = Some(asked);
                asked
            }
        };
        if class != Class::Prop {
            return true;
        }
        // A player's car in it (`0x592D00`): heard at any strength; else
        // from 10.
        if !event.human && strength < PROP_ADMISSION {
            self.refuse(index);
            return false;
        }
        !self.prop_busy(event.pair.prop())
    }

    /// `0x46A687`: whether a pattern of the same prop still plays, looked
    /// for in the events' order as far as the first with no prop in its pair,
    /// as the original looks.
    fn prop_busy(&self, prop: Option<(usize, usize)>) -> bool {
        self.events
            .iter()
            .filter(|event| !event.over)
            .take_while(|event| event.pair.prop().is_some())
            .any(|event| event.pair.prop() == prop && event.state.sounding())
    }

    /// `0x481850`: the waiting hits that start, those that give their place
    /// up for them stopped; then the world's scrapes, with a hit or without
    /// (`0x481F30`).
    fn start(&mut self, waiting: &[usize], wired: bool, out: &mut Vec<Hit>) {
        if waiting.is_empty() {
            return;
        }
        let playing = self.events.iter().filter(|e| e.state.sounding()).count();
        let free = BUDGET.saturating_sub(playing);
        if waiting.len() <= free {
            for &index in waiting {
                self.start_one(index, wired, out);
            }
        } else {
            let sounding: Vec<usize> = (0..self.events.len())
                .filter(|&index| self.events[index].state.sounding())
                .collect();
            let claims = |list: &[usize]| -> Vec<(bool, f32)> {
                let claim = |&index: &usize| {
                    let event = &self.events[index];
                    (event.human, event.asked.map_or(0.0, |(_, _, away)| away))
                };
                list.iter().map(claim).collect()
            };
            let order: Vec<usize> = ranked(&claims(waiting))
                .into_iter()
                .map(|k| waiting[k])
                .collect();
            let (placed, left) = order.split_at(free);
            let taken = schedule(&claims(left), &claims(&sounding), BUDGET, BUDGET);
            for &index in placed {
                self.start_one(index, wired, out);
            }
            for (starts, stops) in taken {
                if let Some(stopped) = stops.map(|k| &mut self.events[sounding[k]]) {
                    if let Some(&hit) = stopped.state.hit() {
                        stopped.state = State::Over(hit);
                    }
                }
                self.start_one(left[starts], wired, out);
            }
        }
        for &index in waiting {
            let event = &self.events[index];
            if event.pair.class() == Class::World && !event.over && !event.scraping {
                self.events[index].scraping = event.receiver.is_some() || self.bind(index, wired);
            }
            let event = &self.events[index];
            if event.state == State::Waiting && event.begun == event.last_tick {
                self.refused += 1;
            }
        }
    }

    /// `0x46A5EF`: the event's receiver, the first free; with none it is let
    /// go. Unwired there are none to take.
    fn bind(&mut self, index: usize, wired: bool) -> bool {
        if !wired {
            return true;
        }
        let event = &mut self.events[index];
        let (receiver, new) = collision_bind(&mut self.receivers, event.receiver);
        event.receiver = receiver;
        event.first |= new;
        if receiver.is_none() {
            event.over = true;
            self.refuse(index);
            return false;
        }
        true
    }

    /// `0x46A540`: a hit's receiver and its pattern.
    fn start_one(&mut self, index: usize, wired: bool, out: &mut Vec<Hit>) {
        if !self.bind(index, wired) {
            return;
        }
        let event = self.events[index];
        let class = event.pair.class();
        let (kind, strength, _) = event.asked.unwrap_or_default();
        let ordinal = match class {
            Class::World => self.selectors.world(kind, strength),
            Class::Cars => self.selectors.cars(kind, strength),
            Class::Prop => self
                .selectors
                .prop(kind, category(event.material), strength),
        };
        let hit = Hit {
            id: event.id,
            car: event.car,
            pair: event.pair,
            class,
            kind,
            strength,
            ordinal,
            receiver: event.receiver,
            point: event.point,
            splash: (class == Class::Prop && category(event.material) == SPLASH_CATEGORY)
                .then(|| splash_share(event.speed)),
        };
        self.events[index].state = if wired {
            State::Queued(hit)
        } else {
            out.push(hit);
            State::Playing(hit)
        };
    }

    /// Each receiver's source this frame, for the mix.
    pub fn sources(&self) -> [Option<Source>; RECEIVERS] {
        let mut out = [None; RECEIVERS];
        for event in &self.events {
            let Some(r) = event.receiver else {
                continue;
            };
            let (kind, strength, _) = event.asked.unwrap_or_default();
            out[r] = Some(Source {
                first: event.first,
                new_hit: event.state.sounding(),
                strength,
                kind,
                // `0x479970`: the scrape's follows its contact.
                point: match event.state.hit() {
                    Some(hit) if !event.scraping => hit.point,
                    _ => event.point,
                },
            });
        }
        out
    }

    /// The mix has ticked: every receiver's first update heard, and the
    /// hits that waited for it returned.
    pub fn heard(&mut self) -> Vec<Hit> {
        let mut out = Vec::new();
        for event in &mut self.events {
            if let State::Queued(hit) = event.state {
                event.state = State::Playing(hit);
                out.push(hit);
            }
            event.first = false;
        }
        out
    }

    /// Whether hit `id`'s pattern plays on: not once another took its place.
    pub fn sounding(&self, id: u32) -> bool {
        self.event(id).is_some_and(|event| event.state.sounding())
    }

    /// Whether hit `id`'s control lives (`0x481C6A`): while its contact or
    /// its pattern does.
    pub fn holds(&self, id: u32) -> bool {
        self.event(id).is_some()
    }

    /// `0x46A3AB`: hit `id`'s pattern has ended.
    pub fn finished(&mut self, id: u32) {
        for event in self.events.iter_mut().filter(|event| event.id == id) {
            if let State::Playing(hit) = event.state {
                event.state = State::Over(hit);
            }
        }
    }

    fn event(&self, id: u32) -> Option<&Event> {
        self.events.iter().find(|event| event.id == id)
    }

    /// The scrapes this frame: one for each world's event that has asked for
    /// its hit, any car's, in the events' order (two cars' make none,
    /// `0x46A4E7`'s return for class 1; a prop's none, its control never
    /// reaching `0x46A460`). Wired, each holds its hit's receiver.
    pub fn scrapes(&self) -> Vec<Scrape> {
        self.events
            .iter()
            .filter(|e| e.scraping && !e.over)
            .map(|e| Scrape {
                car: e.car,
                pair: e.pair,
                receiver: e.receiver,
                slide: e.slide,
                pitch: pitch(e.slide, false),
            })
            .collect()
    }

    /// Events living, receivers bound, refusals since the last call.
    pub fn take_counts(&mut self) -> (usize, usize, u32) {
        let refused = std::mem::take(&mut self.refused);
        (
            self.events.len(),
            self.receivers.iter().filter(|&&r| r).count(),
            refused,
        )
    }

    /// Everything dropped (a scene's end, the mix rebuilt).
    pub fn clear(&mut self) {
        *self = ContactSounds {
            selectors: self.selectors.clone(),
            made: self.made,
            ..ContactSounds::default()
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const UPRIGHT: Pose = Pose {
        position: [0.0; 3],
        forward: [1.0, 0.0, 0.0],
        up_z: 1.0,
    };

    /// `0x46AA20` read from its instructions: a wall's normal gives 4 or 5
    /// by the forward row, a floor's 2, 3 or 4 by the up row. (The six
    /// vectors in `n82_wall_spec.json` swap the two branches.)
    #[test]
    fn the_worlds_request_is_the_instructions() {
        let wall_ahead = [-1.0, 0.0, 0.0];
        let wall_beside = [0.0, 1.0, 0.0];
        let floor = [0.0, 0.0, 1.0];
        assert_eq!(world_request(wall_ahead, None), 4);
        assert_eq!(world_request(wall_ahead, Some(&UPRIGHT)), 4);
        assert_eq!(world_request(wall_beside, Some(&UPRIGHT)), 5);
        // 45 degrees exactly is not past it: a side hit.
        let diagonal = [-STEEP, STEEP, 0.0];
        assert_eq!(world_request(diagonal, Some(&UPRIGHT)), 5);
        assert_eq!(world_request(floor, Some(&UPRIGHT)), 3);
        let roof = Pose {
            up_z: -1.0,
            ..UPRIGHT
        };
        assert_eq!(world_request(floor, Some(&roof)), 2);
        let side = Pose {
            up_z: 0.5,
            ..UPRIGHT
        };
        assert_eq!(world_request(floor, Some(&side)), 4);
        let lying = Pose {
            up_z: 0.05,
            ..UPRIGHT
        };
        assert_eq!(world_request(floor, Some(&lying)), 2);
        // A zero normal is (1, 0, 0) (`0x43CF10`), a wall; the raw normal's
        // dot is 0: a side hit.
        assert_eq!(world_request([0.0; 3], Some(&UPRIGHT)), 5);
    }

    /// `0x46A770`: parallel cars meeting beside each other swipe; a nose
    /// into a door, or two noses, crash.
    #[test]
    fn the_cars_request() {
        let a = UPRIGHT;
        let b = Pose {
            position: [0.0, 2.0, 0.0],
            ..UPRIGHT
        };
        assert_eq!(cars_request(&a, &b, [0.0, 1.0, 0.0]), 1);
        // Nose to tail along the same line: a crash.
        let ahead = Pose {
            position: [5.0, 0.0, 0.0],
            ..UPRIGHT
        };
        assert_eq!(cars_request(&a, &ahead, [2.5, 0.0, 0.0]), 0);
        // Head on, opposite ways: still parallel, still on both lines.
        let oncoming = Pose {
            position: [5.0, 0.0, 0.0],
            forward: [-1.0, 0.0, 0.0],
            up_z: 1.0,
        };
        assert_eq!(cars_request(&a, &oncoming, [2.5, 0.0, 0.0]), 0);
        // A T-bone: not parallel.
        let across = Pose {
            position: [0.0, 3.0, 0.0],
            forward: [0.0, -1.0, 0.0],
            up_z: 1.0,
        };
        assert_eq!(cars_request(&a, &across, [0.0, 1.0, 0.0]), 0);
    }

    fn wall(slide: f32, quantity: f32) -> Contact {
        Contact {
            car: PLAYER,
            pose: UPRIGHT,
            human: true,
            pair: Pair::World,
            quantity,
            slide,
            normal: [-1.0, 0.0, 0.0],
            point: [2.0, 0.0, 0.5],
            material: 0,
            surface: 0,
            velocity: [0.0; 3],
            other: None,
        }
    }

    /// A wall struck head on: one hit, pattern 38 on, while the contact
    /// keeps coming; a new event 0.3 s after the last.
    #[test]
    fn one_hit_an_event() {
        let mut sounds = ContactSounds::default();
        let hits = sounds.step(0, &[wall(3.0, 30.0)], false);
        assert_eq!(hits.len(), 1);
        let hit = hits[0];
        assert_eq!((hit.class, hit.kind), (Class::World, 4));
        // 30 over 60: 63; curve 9, tier trunc(-4 x 0.7109) = -2: 38 + 0 + 8.
        assert_eq!(hit.strength, 63);
        assert_eq!(hit.ordinal, 46);
        // Rubbing on for a second, a contact every frame: no more hits.
        for frame in 1..60 {
            let now = frame * 4_000 / 60;
            assert!(sounds.step(now, &[wall(3.0, 1.0)], false).is_empty());
            assert!(!sounds.scrapes().is_empty());
        }
        // Clear of it for 0.3 s: the event ends, the scrape with it.
        let last = 59 * 4_000 / 60;
        assert!(sounds.step(last + 1_199, &[], false).is_empty());
        assert!(!sounds.scrapes().is_empty());
        sounds.step(last + 1_200, &[], false);
        assert!(sounds.scrapes().is_empty());
        // Its counter moved: the next is 47.
        let hits = sounds.step(last + 1_300, &[wall(3.0, 30.0)], false);
        assert_eq!(hits[0].ordinal, 47);
    }

    /// A contact with no slide waits for one (`0x459890`).
    #[test]
    fn no_slide_no_hit_yet() {
        let mut sounds = ContactSounds::default();
        assert!(sounds.step(0, &[wall(0.0, 5.0)], false).is_empty());
        let hits = sounds.step(66, &[wall(0.5, 5.0)], false);
        assert_eq!(hits.len(), 1);
        // Both steps' impulses summed: 10 over 60.
        assert_eq!(hits[0].strength, 21);
    }

    /// Every pattern playing has ended.
    fn end_all(sounds: &mut ContactSounds) {
        let ids: Vec<u32> = sounds.events.iter().map(|event| event.id).collect();
        for id in ids {
            sounds.finished(id);
        }
    }

    /// Wired: a hit takes the first free receiver, waits for the mix's
    /// first update, and frees it when its event and its pattern have both
    /// ended; with five playing (`0x7ECBC8`), a sixth plays nothing.
    #[test]
    fn receivers() {
        let mut sounds = ContactSounds::default();
        let mut contacts: Vec<Contact> = (0..7)
            .map(|i| Contact {
                car: PLAYER,
                pose: UPRIGHT,
                human: true,
                pair: Pair::Prop { record: 1, prop: i },
                quantity: 3.0,
                slide: 0.0,
                normal: [1.0, 0.0, 0.0],
                point: [0.0; 3],
                material: MATERIALS[4],
                surface: 0,
                velocity: [0.0; 3],
                other: None,
            })
            .collect();
        assert!(sounds.step(0, &contacts, true).is_empty());
        let sources = sounds.sources();
        assert!(sources[..5]
            .iter()
            .all(|s| s.is_some_and(|s| s.first && s.new_hit)));
        let source = sources[0].unwrap();
        // A cone (category 4) at 3 m/s: strength 50, request 7.
        assert_eq!((source.kind, source.strength), (7, 50));
        let (_, bound, refused) = sounds.take_counts();
        assert_eq!((bound, refused), (5, 2));
        let hits = sounds.heard();
        assert_eq!(hits.len(), 5);
        assert_eq!(hits[0].receiver, Some(0));
        assert!(sounds.sources()[0].is_some_and(|s| !s.first && s.new_hit));
        assert!(sounds.heard().is_empty());
        contacts.clear();
        // Their contacts over, their patterns not.
        sounds.step(1_200, &contacts, true);
        assert_eq!(sounds.take_counts(), (5, 5, 0));
        assert!(hits.iter().all(|hit| sounds.sounding(hit.id)));
        sounds.finished(hits[0].id);
        assert!(!sounds.sounding(hits[0].id) && sounds.holds(hits[0].id));
        sounds.step(1_266, &contacts, true);
        assert!(!sounds.holds(hits[0].id));
        assert_eq!(sounds.take_counts(), (4, 4, 0));
        // One nobody ever says has ended goes in ten seconds.
        sounds.step(40_100, &contacts, true);
        assert_eq!(sounds.take_counts(), (0, 0, 0));
    }

    /// A racer's contact (S13 step 5 Task 4): its car's key and pose, no
    /// player in its pair.
    fn racer(slot: CarKey, pose: Pose, pair: Pair, quantity: f32, slide: f32) -> Contact {
        Contact {
            car: slot,
            pose,
            human: false,
            pair,
            quantity,
            slide,
            normal: [0.0, 0.0, 1.0],
            point: [0.0, 1.0, 0.0],
            material: MATERIALS[4],
            surface: 0,
            velocity: [0.0; 3],
            other: None,
        }
    }

    /// Traffic's keys and their names.
    #[test]
    fn traffic_has_its_own_keys() {
        assert_eq!(traffic(3), 0x1_0003);
        assert_eq!(traffic_index(traffic(3)), Some(3));
        assert_eq!(traffic_index(2), None);
        assert_eq!(traffic_index(PLAYER), None);
        assert_eq!(key_name(PLAYER), "player");
        assert_eq!(key_name(2), "racer 2");
        assert_eq!(key_name(traffic(3)), "traffic 3");
    }

    /// Traffic's events are cars' (S13 step 5 Task 4: no role test): two
    /// traffic cars hit as cars, a woken one's world event scrapes, its
    /// prop from strength 10; unwired none (ours, as the racers'); the
    /// player's and traffic's events on one car are two.
    #[test]
    fn traffic_is_heard_as_cars() {
        let mut sounds = ContactSounds::default();
        let pair = racer(traffic(1), UPRIGHT, Pair::Car(traffic(2)), 30.0, 1.0);
        assert!(sounds.step(0, &[pair], false).is_empty());
        assert!(sounds.heard().is_empty());
        let mut sounds = ContactSounds::default();
        sounds.step(0, &[pair], true);
        let hits = sounds.heard();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].class, Class::Cars);
        let mut sounds = ContactSounds::default();
        sounds.step(
            0,
            &[racer(traffic(4), UPRIGHT, Pair::World, 30.0, 1.0)],
            true,
        );
        assert_eq!(sounds.scrapes()[0].car, traffic(4));
        let mut sounds = ContactSounds::default();
        let prop = |prop| Pair::Prop { record: 3, prop };
        sounds.step(
            0,
            &[
                racer(traffic(4), UPRIGHT, prop(0), 0.5, 0.0),
                racer(traffic(4), UPRIGHT, prop(1), 0.6, 0.0),
            ],
            true,
        );
        assert_eq!(sounds.take_counts(), (2, 1, 1));
        let mut sounds = ContactSounds::default();
        let player = Contact {
            pair: Pair::Car(traffic(2)),
            ..wall(1.0, 30.0)
        };
        sounds.step(0, &[player, pair], true);
        assert_eq!(sounds.take_counts().0, 2);
        // Seven new events, traffic's and the player's: five patterns, a
        // sixth receiver for a scrape with none.
        let mut sounds = ContactSounds::default();
        let mut seven = vec![player];
        seven.extend((1..7).map(|k| racer(traffic(k), UPRIGHT, Pair::World, 30.0, 1.0)));
        sounds.step(0, &seven, true);
        assert_eq!(sounds.scrapes().len(), 5);
        let (_, bound, refused) = sounds.take_counts();
        assert_eq!((bound, refused), (6, 2));
        assert_eq!(sounds.heard().len(), BUDGET);
    }

    /// Every car's world contact is its own event, its request by its own
    /// pose (`0x46AA20`): the player upright on a floor 3, a racer on its
    /// roof on the same floor 2; each takes the next free receiver.
    #[test]
    fn every_car_its_own_event() {
        let mut sounds = ContactSounds::default();
        let floor = Contact {
            normal: [0.0, 0.0, 1.0],
            ..wall(1.0, 30.0)
        };
        let roof = Pose {
            up_z: -1.0,
            ..UPRIGHT
        };
        let contacts = [floor, racer(1, roof, Pair::World, 30.0, 1.0)];
        assert!(sounds.step(0, &contacts, true).is_empty());
        let hits = sounds.heard();
        let got: Vec<_> = hits.iter().map(|h| (h.car, h.kind, h.receiver)).collect();
        assert_eq!(got, [(PLAYER, 3, Some(0)), (1, 2, Some(1))]);
        assert_eq!(sounds.take_counts(), (2, 2, 0));
    }

    /// A prop with no player in its pair is heard only from strength 10
    /// (`0x46A670`), its request 7 as the player's (a car in the pair); the
    /// player's at any strength.
    #[test]
    fn a_racers_prop_from_strength_10() {
        let mut sounds = ContactSounds::default();
        let prop = |prop| Pair::Prop { record: 3, prop };
        let contacts = [
            // 0.5 over 7.5: 8; 0.6: 10.
            racer(1, UPRIGHT, prop(0), 0.5, 0.0),
            racer(1, UPRIGHT, prop(1), 0.6, 0.0),
            Contact {
                pair: prop(2),
                quantity: 0.5,
                material: MATERIALS[4],
                surface: 0,
                velocity: [0.0; 3],
                ..wall(0.0, 0.0)
            },
        ];
        sounds.step(0, &contacts, true);
        let hits = sounds.heard();
        let got: Vec<_> = hits.iter().map(|h| (h.car, h.kind, h.strength)).collect();
        assert_eq!(got, [(1, 7, 10), (PLAYER, 7, 8)]);
        assert_eq!(sounds.take_counts(), (3, 2, 1));
    }

    /// The six receivers are the cars' together: the player and five racers
    /// bind them all, the fifth for its scrape alone, a sixth racer's hit
    /// plays nothing, and so does the player's next one until a receiver
    /// frees.
    #[test]
    fn the_receivers_are_shared() {
        let mut sounds = ContactSounds::default();
        let mut contacts = vec![wall(1.0, 30.0)];
        contacts.extend((1..=6).map(|slot| racer(slot, UPRIGHT, Pair::World, 30.0, 1.0)));
        sounds.step(0, &contacts, true);
        assert_eq!(sounds.take_counts(), (7, 6, 2));
        sounds.heard();
        let traffic = Contact {
            pair: Pair::Car(0x1_0000),
            other: Some(UPRIGHT),
            ..wall(1.0, 30.0)
        };
        sounds.step(66, &[wall(1.0, 1.0), traffic], true);
        assert_eq!(sounds.take_counts(), (8, 6, 1));
        // The racers' events and patterns end while the player's wall lives
        // on; the player's next binds receiver 1.
        end_all(&mut sounds);
        sounds.step(1_250, &[wall(1.0, 1.0)], true);
        let late = Contact {
            pair: Pair::Car(0x1_0001),
            other: Some(UPRIGHT),
            ..wall(1.0, 30.0)
        };
        sounds.step(1_316, &[wall(1.0, 1.0), late], true);
        sounds.heard();
        let bound: Vec<_> = sounds.sources().iter().map(Option::is_some).collect();
        assert_eq!(bound, [true, true, false, false, false, false]);
    }

    /// Unwired, a racer's contacts are not heard: no event, no hit, no
    /// scrape; the player's are.
    #[test]
    fn unwired_the_players_alone() {
        let mut sounds = ContactSounds::default();
        let contacts = [wall(3.0, 30.0), racer(2, UPRIGHT, Pair::World, 30.0, 3.0)];
        let hits = sounds.step(0, &contacts, false);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].car, PLAYER);
        let scrapes = sounds.scrapes();
        assert_eq!(scrapes.len(), 1);
        assert_eq!(scrapes[0].car, PLAYER);
        assert_eq!(sounds.take_counts(), (1, 0, 0));
    }

    /// One scrape a world's event that has hit, any car's, each its own
    /// receiver and IN4 (`0x479AD0`); a pair of racers swipes by the first's
    /// pose (`0x46A770`) and holds its receiver, but scrapes not (class 1
    /// returns at `0x46A4E7`); an event's end takes its scrape alone.
    #[test]
    fn a_scrape_an_event() {
        let mut sounds = ContactSounds::default();
        let beside = Pose {
            position: [0.0, 2.0, 0.0],
            ..UPRIGHT
        };
        let pair = Contact {
            other: Some(beside),
            ..racer(2, UPRIGHT, Pair::Car(0x2_0003), 10.0, 10.0)
        };
        let contacts = [
            wall(20.0, 30.0),
            pair,
            racer(3, UPRIGHT, Pair::World, 30.0, 10.0),
        ];
        sounds.step(0, &contacts, true);
        let hits = sounds.heard();
        assert_eq!((hits[1].class, hits[1].kind), (Class::Cars, 1));
        assert_eq!(hits[1].receiver, Some(1));
        let scrapes = sounds.scrapes();
        let got: Vec<_> = scrapes
            .iter()
            .map(|s| (s.car, s.pair, s.receiver, s.pitch))
            .collect();
        // 20 of 40: 63; 10 of 40: 31.
        assert_eq!(
            got,
            [
                (PLAYER, Pair::World, Some(0), 63),
                (3, Pair::World, Some(2), 31)
            ]
        );
        sounds.step(1_000, &[wall(20.0, 1.0)], true);
        sounds.step(1_200, &[wall(20.0, 1.0)], true);
        let scrapes = sounds.scrapes();
        assert_eq!(scrapes.len(), 1);
        assert_eq!((scrapes[0].car, scrapes[0].pair), (PLAYER, Pair::World));
    }

    /// A loose prop's touch at `change` metres a second.
    fn loose(prop: usize, against: Against, change: f32) -> Contact {
        Contact::of_loose(&crate::props::Touch {
            record: 3,
            prop,
            against,
            change,
            slide: 0.5,
            point: [prop as f32, 0.0, 0.0],
            normal: [0.0, 0.0, 1.0],
            material: MATERIALS[6],
        })
    }

    /// Item 45: an oil drum landing is heard, its request 8 and its pattern
    /// from six past its category's first (`0x479B40`), from strength 10,
    /// 0.6 m/s; softer than that never, whatever its contact does next.
    #[test]
    fn a_loose_prop_is_heard_from_strength_10() {
        for (change, heard) in [(0.4, None), (0.58, None), (0.6, Some(10)), (3.0, Some(50))] {
            let mut sounds = ContactSounds::default();
            assert!(sounds
                .step(0, &[loose(1, Against::Ground, change)], true)
                .is_empty());
            // Harder within the same contact: its strength is its first's.
            sounds.step(66, &[loose(1, Against::Ground, 9.0)], true);
            let hits = sounds.heard();
            assert_eq!(hits.first().map(|hit| hit.strength), heard, "{change}");
            for hit in hits {
                assert_eq!((hit.kind, hit.class, hit.car), (8, Class::Prop, NO_CAR));
                let base = i32::from(COLLISION_BASES[5]) + 6;
                assert!(hit.ordinal as i32 >= base, "{}", hit.ordinal);
            }
            assert!(sounds.scrapes().is_empty());
        }
        // Unwired none, as every contact with no player in it (ours).
        let mut sounds = ContactSounds::default();
        let touch = loose(1, Against::Wall, 3.0);
        assert!(sounds.step(0, &[touch], false).is_empty());
        assert_eq!(sounds.take_counts(), (0, 0, 0));
        // And none 100 m from the player.
        sounds.player = [150.0, 0.0, 0.0];
        sounds.step(0, &[touch], true);
        assert!(sounds.heard().is_empty());
    }

    /// `0x46A670`: a prop struck off the car is not heard on the ground, nor
    /// on a wall, while its first pattern plays; once that has ended its next
    /// impulse is. Another prop is.
    #[test]
    fn one_pattern_a_prop() {
        let mut sounds = ContactSounds::default();
        let struck = Contact {
            pair: Pair::Prop { record: 3, prop: 1 },
            material: MATERIALS[6],
            ..wall(1.0, 4.0)
        };
        sounds.step(0, &[struck], true);
        let first = sounds.heard()[0];
        let ground = loose(1, Against::Ground, 2.0);
        sounds.step(66, &[ground, loose(1, Against::Wall, 2.0)], true);
        assert!(sounds.heard().is_empty());
        sounds.step(132, &[ground, loose(2, Against::Prop(3, 4), 2.0)], true);
        let hits = sounds.heard();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].pair.prop(), Some((3, 2)));
        sounds.finished(first.id);
        sounds.step(198, &[ground], true);
        let hits = sounds.heard();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].pair.prop(), Some((3, 1)));
        // Once an event: it rolls on without another.
        sounds.finished(hits[0].id);
        sounds.step(264, &[ground], true);
        assert!(sounds.heard().is_empty());
    }

    /// Item 45: a heap of twelve coming down at once has five patterns, the
    /// nearest's; the player's own hit then takes the farthest's place, and a
    /// thirteenth farther than them all takes none. A place freed, a contact
    /// that goes on asks again.
    #[test]
    fn a_heap_never_has_more_than_five() {
        let mut sounds = ContactSounds::default();
        let heap: Vec<Contact> = (1..=9)
            .map(|k| loose(10 - k, Against::Ground, 2.0))
            .collect();
        sounds.step(0, &heap, true);
        let playing = |hits: &[Hit]| -> Vec<usize> {
            hits.iter()
                .filter_map(|hit| Some(hit.pair.prop()?.1))
                .collect()
        };
        let mut hits = sounds.heard();
        hits.sort_by_key(|hit| hit.pair.prop());
        assert_eq!(playing(&hits), [1, 2, 3, 4, 5]);
        let mine = Contact {
            pair: Pair::Prop {
                record: 3,
                prop: 20,
            },
            material: MATERIALS[6],
            ..wall(1.0, 4.0)
        };
        let far = loose(30, Against::Ground, 2.0);
        sounds.step(66, &[mine, far], true);
        assert_eq!(playing(&sounds.heard()), [20]);
        assert!(!sounds.sounding(hits[4].id));
        assert!(hits[..4].iter().all(|hit| sounds.sounding(hit.id)));
        // A place freed, and a receiver once its contact is over too.
        sounds.finished(hits[0].id);
        sounds.step(1_210, &[], true);
        sounds.step(1_220, &[far], true);
        assert_eq!(playing(&sounds.heard()), [30]);
        let sounding = |sounds: &ContactSounds| {
            let events = sounds.events.iter();
            events.filter(|event| event.state.sounding()).count()
        };
        assert_eq!(sounding(&sounds), BUDGET);
        // Every pattern gone, so is every receiver.
        end_all(&mut sounds);
        sounds.step(4_000, &[], true);
        assert_eq!(sounds.take_counts().0, 0);
        assert!(sounds.receivers.iter().all(|&bound| !bound));
    }

    /// Two dozen barrels driven into a wall, frame by frame as the game does
    /// it, each pattern half a second long: never more than five at once, and
    /// not a sound once the heap has come to rest. Prints how many are heard
    /// and what the touches cost a frame.
    #[test]
    fn a_heap_is_heard_and_then_quiet() {
        use crate::props::{CarBody, PropWorld};
        use crate::smokeables::PropModel;
        let barrel = PropModel {
            key: 1,
            name: "ZCS_Barrel_A".into(),
            mass: 0.1,
            inertia: [0.0282, 0.0282, 0.022],
            centre_of_mass: [0.0, 0.0, 0.72],
            lifetime: 0.0,
            anchor: 0.0,
            restitution: 0.1,
            friction: 0.1,
            material: MATERIALS[6],
            surface: 0,
            torn_effect: 0,
            struck_effect: 0,
        };
        let places: Vec<_> = (0..24)
            .map(|k| crate::smokeables::CookedProp {
                model_key: 1,
                section: 0,
                instance: 0,
                origin: [12.0 + (k / 6) as f32 * 0.9, (k % 6) as f32 * 0.8 - 2.0, 0.0],
                axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
                local_min: [-0.35, -0.35, 0.0],
                local_max: [0.35, 0.35, 1.2],
            })
            .collect();
        let wall = [
            [[20.0, -6.0, 0.0], [20.0, 6.0, 0.0], [20.0, 6.0, 3.0]],
            [[20.0, -6.0, 0.0], [20.0, 6.0, 3.0], [20.0, -6.0, 3.0]],
        ];
        let mut props = PropWorld::new(&[barrel]);
        props.insert_record(1, &places);
        let mut car = CarBody {
            centre: [9.0, 0.0, 0.7],
            forward: [1.0, 0.0],
            half: [2.2, 0.9, 0.6],
            velocity: [25.0, 0.0],
            vertical_speed: 0.0,
            yaw_rate: 0.0,
            mass: 1_400.0,
            yaw_inertia: 2_400.0,
        };
        let mut sounds = ContactSounds::default();
        let mut contacts = Vec::with_capacity(96);
        let (mut playing, mut heard, mut last) = (Vec::<(u32, usize)>::new(), 0, 0);
        let (mut most, mut touches, mut took) = (0, 0, 0.0f64);
        for frame in 0..900usize {
            for _ in 0..2 {
                if frame < 15 {
                    car.centre[0] += car.velocity[0] / 120.0;
                    let response = props.strike(&car);
                    car.velocity[0] += response.delta_velocity[0];
                    car.velocity[1] += response.delta_velocity[1];
                }
                props.step(1.0 / 120.0, &mut |_, _| Some(0.0));
                props.collide(1.0 / 120.0, &mut |_, _, out| out.extend(wall));
            }
            let started = std::time::Instant::now();
            contacts.clear();
            contacts.extend(props.touches().map(|touch| Contact::of_loose(&touch)));
            sounds.step(frame as u32 * 67, &contacts, true);
            let hits = sounds.heard();
            took += started.elapsed().as_secs_f64();
            touches = touches.max(contacts.len());
            heard += hits.len();
            if !hits.is_empty() {
                last = frame;
            }
            playing.extend(hits.iter().map(|hit| (hit.id, frame + 30)));
            playing.retain(|&(id, until)| {
                if !sounds.sounding(id) {
                    return false;
                }
                if frame >= until {
                    sounds.finished(id);
                }
                frame < until
            });
            most = most.max(playing.len());
        }
        println!(
            "{heard} heard, {most} at once, the last {:.1} s in; {touches} touches a frame at most, {:.1} us a frame",
            last as f32 / 60.0,
            took * 1e6 / 900.0
        );
        assert!(heard > 5);
        assert!(most <= BUDGET);
        assert!(last < 600, "{last}");
        assert_eq!(contacts.len(), 0);
        assert_eq!(sounds.take_counts().0, 0);
    }
}
