//! Collision effects (item 211, `tools/research-sparks/REPORT.md`): the
//! sparks, splinters, grass and smoke the original fires on a contact and
//! under a car that bottoms out.
//!
//! **The system.** No flare and no renderer of their own: the ordinary
//! `0x35021` emitters of `GLOBALB.BUN`, fired as bursts (`0x491E50` with a
//! negative time, [`births`]) through a manager of 7 slots by 29 surfaces
//! (`[0x883E68]`), each slot's group named in the surface's row
//! (`car_surface`'s `bottom_out`, `hit`, `scrape`).
//!
//! **A contact** (`0x5A9620`, from every pair response `0x5AF0E0`;
//! [`contact`]): nothing further than [`REACH`] from the player in the
//! ground's plane; the surface the higher priority of the two bodies'
//! (`0x592C10`, a car 28); a scrape (slot 6) when the slide passes the
//! row's `+0x90`, carried by the faster body's velocity, and a hit (slot 5)
//! when the impulse passes its `+0x84`, carried by nothing; each at its
//! [`strength`] along the row's range, at the contact point with no turn
//! (`0x5DC4C0`).
//!
//! **The bottom-out** (`0x5F5730`, `0x5F5D01..0x5F5DA6`; [`bottom_out`]):
//! with three wheels down or more, the wheels' full-bump impulses of the
//! frame summed against the surface under the car's `+0x78..+0x7C`, the
//! effect at the car's attachment (`0x615CC0`; the definition's `+0x5C`, 2
//! the rear axle's middle).
//!
//! **A prop's own** ([`PropBursts`]; `0x5ADF90`, `0x5A8D50`, `0x48BC50`,
//! `0x5A8C80`): a barrel's water, a greenhouse door's glass. A prop model's
//! record names two groups, fired once a body: `+0x88`'s at its first real
//! strike, running on from the moving body, and `+0x84`'s when its anchor
//! gives, from where it stood. Each emitter runs its definition's own time
//! (`+0x24`), unless the body goes first.
//!
//! Ours: the frame hold sheds these with the car's other effects (they run
//! in `main.rs`'s `car_fx`, whose retention is the hold's smoke share), and
//! Particle System stops their births, as the original's `+0x21` does.

use crate::car_surface;

/// Ours: a scrape's bursts a second. The original fires one burst a pair's
/// response (`0x5A9620`), and its world contact runs once a drawn frame
/// (`0x5FFA50`, `tools/research-physics-step/REPORT.md`): 60 a second on
/// the PC the sparks were compared with (run 0381, the Author's test 11:
/// "in the pc version they live long enough to be visible behind the
/// car"). The port's contacts run at 120 Hz or more, so a car's scrape
/// keeps [`ScrapeClock`]'s ticks of them; a hit, one event, keeps all.
pub const SCRAPE_RATE: f64 = 60.0;

/// The clock that thins a scrape's bursts to [`SCRAPE_RATE`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScrapeClock {
    seconds: f64,
}

impl ScrapeClock {
    /// The ticks of [`SCRAPE_RATE`] a frame of `dt` seconds holds.
    pub fn ticks(&mut self, dt: f32) -> usize {
        let before = (self.seconds * SCRAPE_RATE).floor();
        self.seconds += f64::from(dt.max(0.0));
        let after = (self.seconds * SCRAPE_RATE).floor();
        // A whole number of ticks off, so the next frame's count holds.
        if self.seconds >= 3600.0 {
            self.seconds -= 3600.0;
        }
        (after - before) as usize
    }
}

/// Whether the `index`th of one car's `count` scrape bursts of a frame is
/// fired: `ticks` of them, spread evenly; all when there are no more.
pub fn scrape_kept(index: usize, count: usize, ticks: usize) -> bool {
    count <= ticks || (index + 1) * ticks / count > index * ticks / count
}

/// `0x7A182C`: how far, in the ground's plane, from the nearest human car
/// (`0x5F0FB0`, `[0x890080]`) a contact still fires its effects.
pub const REACH: f32 = 50.0;
/// A car's surface (`0x5AEED0`), and the one the port gives a wall whose
/// polygon is not the original's own collision: `SOLID_WALL`, 91.7 % of
/// Bayview's upright polygons and every race barrier's
/// (`tools/research-sparks/wall_census.txt`; ours).
pub const CAR: u8 = 28;

/// The groups the surface rows name for these slots (`0x800EE0`'s
/// `+0x74`, `+0x80`, `+0x8C`); `XECS_PLASTIC_WALL` and `XECS_GLASS_WALL`
/// have no definition in any bundle, so draw nothing.
pub const GROUPS: [&str; 8] = [
    "XECS_SOLID_WALL",
    "XECI_CAR",
    "XEBO_ROAD",
    "XEBO_DIRT",
    "XECS_WOOD_WALL",
    "XECS_GRASS",
    "XECS_PLASTIC_WALL",
    "XECS_GLASS_WALL",
];
pub const WALL: u8 = 20;

/// A struck polygon's surface (`0x593D90`: the plane's `+0x0B`, the flags'
/// low byte): the original's collision's own, [`WALL`] for the port's.
pub fn polygon_surface(original: bool, flags: u16) -> u8 {
    if original {
        car_surface::of_flags(flags)
    } else {
        WALL
    }
}

/// The faster of two bodies' velocities (`0x5A9620`: a scrape's effects
/// take it).
pub fn faster(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    let speed = |v: [f32; 3]| v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    if speed(b) > speed(a) {
        b
    } else {
        a
    }
}

/// The bottom-out's wheels down at least (`0x5F5D01`).
pub const BOTTOM_OUT_WHEELS: usize = 3;
/// A burst's interval when its rate draws 0 or less (`0x784358`), and the
/// longest (`0x78DA30`).
pub const IDLE_INTERVAL: f32 = 0.1;
pub const LONGEST_INTERVAL: f32 = 240.0;

/// Which of the manager's slots a burst is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// Slot 4, `CARFX_BOTTOM_OUT`.
    BottomOut,
    /// Slot 5, a contact's impulse.
    Hit,
    /// Slot 6, a contact's slide.
    Scrape,
}

impl Kind {
    /// The manager's slot.
    pub fn slot(self) -> usize {
        match self {
            Kind::BottomOut => 4,
            Kind::Hit => 5,
            Kind::Scrape => 6,
        }
    }
}

/// One burst to fire: its slot, the surface whose group it is, the group's
/// name and its strength, 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Burst {
    pub kind: Kind,
    pub surface: u8,
    pub group: &'static str,
    pub t: f32,
}

/// `0x5A9620`'s ramp: `value` along `lo..hi`, clamped to 0..1, 0 when the
/// range is narrower than `1e-5`.
pub fn strength(value: f32, lo: f32, hi: f32) -> f32 {
    if (hi - lo).abs() <= 1e-5 {
        return 0.0;
    }
    ((value - lo) / (hi - lo)).clamp(0.0, 1.0)
}

/// `0x5A9620`: a contact between bodies of surfaces `first` and `second`
/// (`first` taking a tie), its impulse (normal and friction, t m/s, before
/// `0x5A0B00`'s scale) and slide (m/s along the contact), `reach` metres
/// from the player in the ground's plane: the scrape, then the hit.
pub fn contact(first: u8, second: u8, impulse: f32, slide: f32, reach: f32) -> Vec<Burst> {
    let mut bursts = Vec::new();
    if !(reach < REACH) {
        return bursts;
    }
    let surface = car_surface::dominant(first, second);
    let row = car_surface::get(surface);
    if let Some((group, lo, hi)) = row.scrape {
        if slide > lo {
            bursts.push(Burst {
                kind: Kind::Scrape,
                surface,
                group,
                t: strength(slide, lo, hi),
            });
        }
    }
    if let Some((group, lo, hi)) = row.hit {
        if impulse > lo {
            bursts.push(Burst {
                kind: Kind::Hit,
                surface,
                group,
                t: strength(impulse, lo, hi),
            });
        }
    }
    bursts
}

/// `0x5F5D01..0x5F5DA6`: a car with `wheels_down` wheels on the ground over
/// `surface`, its wheels' full-bump impulses this frame summed to `shock`
/// (t m/s): the bottom-out's burst, when it has a group and a strength.
pub fn bottom_out(wheels_down: usize, surface: u8, shock: f32) -> Option<Burst> {
    if wheels_down < BOTTOM_OUT_WHEELS {
        return None;
    }
    let (group, lo, hi) = car_surface::get(surface).bottom_out?;
    let t = strength(shock, lo, hi);
    (t > 0.0).then_some(Burst {
        kind: Kind::BottomOut,
        surface,
        group,
        t,
    })
}

/// `0x491E50` with a negative time `-t`: the births of a burst. The first
/// interval is 0 (`0x48B830` and every burst leave `+0x18` there), then
/// `budget -= interval; birth; interval = next` while the interval fits;
/// the next drawn from the rate (`rate (1 - share) + random share rate`),
/// `1 / rate'` up to [`LONGEST_INTERVAL`], or [`IDLE_INTERVAL`] for a rate
/// of 0. So `1 + floor(10 t)` for a rate of 0, `1 + floor(rate t)` for a
/// steady one. `random` gives 0 to 1.
pub fn births(rate: f32, share: f32, t: f32, random: &mut dyn FnMut() -> f32) -> usize {
    let mut budget = t.max(0.0);
    let mut interval = 0.0f32;
    let mut count = 0usize;
    while interval <= budget && count < 4096 {
        budget -= interval;
        count += 1;
        let drawn = rate * (1.0 - share) + random() * share * rate;
        interval = if drawn > 0.0 {
            (1.0 / drawn).min(LONGEST_INTERVAL)
        } else {
            IDLE_INTERVAL
        };
    }
    count
}

/// The most of a prop's emitters running at once: two for each loose prop.
const PROP_BURSTS: usize = 2 * crate::props::POOL;

/// One emitter fired by a prop, while it runs.
#[derive(Clone, Copy, Debug, PartialEq)]
struct PropBurst {
    record: usize,
    prop: usize,
    emitter: usize,
    /// The first strike's, which rides the body; else where it stood.
    rides: bool,
    rate: [f32; 2],
    left: f32,
    next_in: f32,
    /// What a torn anchor's births carry: the body's velocity at the first
    /// frame after (`0x5A8CF5`, `+0x504` from 1 to 2).
    carried: Option<[f32; 3]>,
}

/// The births of one frame of a prop's emitter, for the particles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PropBirths {
    pub emitter: usize,
    pub frame: [[f32; 4]; 4],
    pub count: usize,
    pub carried: [f32; 3],
}

/// The effects struck props run (`0x5ADF90`, `0x5A8D50`).
#[derive(Clone, Debug)]
pub struct PropBursts {
    running: Vec<PropBurst>,
    random: u32,
}

impl Default for PropBursts {
    fn default() -> Self {
        PropBursts {
            running: Vec::with_capacity(PROP_BURSTS),
            random: 0x2545_F491,
        }
    }
}

impl PropBursts {
    /// `0x7F3940`'s draw, 0 to 1.
    fn draw(random: &mut u32) -> f32 {
        *random ^= *random << 17;
        *random ^= *random >> 13;
        *random ^= *random << 5;
        (*random & 0x7FFF_FFFF) as f32 * 4.656_613e-10
    }

    /// `0x48BC50`: `emitter` running from now for `duration[0] (1 - share)`
    /// and up to its `share` more, its first birth at once.
    pub fn fire(
        &mut self,
        (record, prop): (usize, usize),
        emitter: usize,
        duration: [f32; 2],
        rate: [f32; 2],
        rides: bool,
    ) {
        if self.running.len() >= PROP_BURSTS {
            return;
        }
        let varied = duration[0] * duration[1];
        self.running.push(PropBurst {
            record,
            prop,
            emitter,
            rides,
            rate,
            left: duration[0] - varied + Self::draw(&mut self.random) * varied,
            next_in: 0.0,
            carried: None,
        });
    }

    /// One frame of `dt` seconds (`0x5A8C80`, `0x491E50`): each emitter's
    /// births handed to `born`, from `seat`, its body's; none is left of a
    /// body that has gone (`0x48BD70`) or of a time run out.
    pub fn step(
        &mut self,
        dt: f32,
        seat: impl Fn(usize, usize) -> Option<crate::props::Seat>,
        mut born: impl FnMut(PropBirths),
    ) {
        let random = &mut self.random;
        self.running.retain_mut(|burst| {
            let Some(seat) = seat(burst.record, burst.prop) else {
                return false;
            };
            let torn = *burst.carried.get_or_insert(seat.velocity);
            let (frame, carried) = if burst.rides {
                (seat.now, seat.velocity)
            } else {
                (seat.stood, torn)
            };
            let mut budget = dt.min(burst.left).max(0.0);
            burst.left -= dt;
            let mut count = 0;
            while burst.next_in <= budget && count < 4096 {
                budget -= burst.next_in;
                count += 1;
                let rate = burst.rate[0] * (1.0 - Self::draw(random) * burst.rate[1]);
                burst.next_in = if rate > 0.0 {
                    (1.0 / rate).min(LONGEST_INTERVAL)
                } else {
                    IDLE_INTERVAL
                };
            }
            burst.next_in -= budget;
            if count > 0 {
                born(PropBirths {
                    emitter: burst.emitter,
                    frame,
                    count,
                    carried,
                });
            }
            burst.left > 0.0
        });
    }

    pub fn is_empty(&self) -> bool {
        self.running.is_empty()
    }

    /// The world made anew or a replay's snapshot put back.
    pub fn clear(&mut self) {
        self.running.clear();
    }
}

/// The frame a contact's burst is born in (`0x5DC4C0`, `0x43C780`): no
/// turn, at the point.
pub fn contact_frame(point: [f32; 3]) -> [[f32; 4]; 4] {
    [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [point[0], point[1], point[2], 1.0],
    ]
}

/// The bottom-out's attachment in the car's own frame (`0x638190`, the
/// render object's `+0x548 + 8 id`): 0 the origin, 1 the front axle's
/// middle, 2 the rear's, 3 and 4 the diagonals, 5 to 8 the wheels;
/// `wheels` front left, front right, rear right, rear left (`w0..w3`).
pub fn attachment(id: u32, wheels: [[f32; 3]; 4]) -> [f32; 3] {
    let middle = |a: [f32; 3], b: [f32; 3]| {
        [
            (a[0] + b[0]) * 0.5,
            (a[1] + b[1]) * 0.5,
            (a[2] + b[2]) * 0.5,
        ]
    };
    match id {
        1 => middle(wheels[0], wheels[1]),
        2 => middle(wheels[2], wheels[3]),
        3 => middle(wheels[0], wheels[2]),
        4 => middle(wheels[1], wheels[3]),
        5..=8 => wheels[id as usize - 5],
        _ => [0.0; 3],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A car's scrape along a wall sparks from 15 m/s of slide, full at 50;
    /// its hit from an impulse of 10, full at 15; nothing beyond 50 m.
    #[test]
    fn a_wall_scrape_and_hit_as_the_original() {
        const WALL: u8 = 20;
        const CAR: u8 = 28;
        assert!(contact(CAR, WALL, 0.0, 15.0, 0.0).is_empty());
        let scrape = contact(CAR, WALL, 0.0, 32.5, 0.0);
        assert_eq!(scrape.len(), 1);
        assert_eq!(
            (scrape[0].kind, scrape[0].surface, scrape[0].group),
            (Kind::Scrape, WALL, "XECS_SOLID_WALL")
        );
        assert!((scrape[0].t - 0.5).abs() < 1e-6);
        let both = contact(CAR, WALL, 20.0, 60.0, 49.0);
        assert_eq!(
            both.iter().map(|b| (b.kind, b.t)).collect::<Vec<_>>(),
            [(Kind::Scrape, 1.0), (Kind::Hit, 1.0)]
        );
        assert!(contact(CAR, WALL, 20.0, 60.0, 50.0).is_empty());
    }

    /// A barrel's water (`BARREL_WATERA`: 0.5 s less up to 0.3 of it, 125 a
    /// second) rides it and stops on time; a torn one's stays where it stood
    /// with the first frame's velocity; a door's glass goes with the door
    /// (`0x48BD70`); the pool of them never grows on the heap.
    #[test]
    fn a_props_emitters_run_their_time() {
        let at = |x: f32| {
            let mut frame = contact_frame([x, 0.0, 1.0]);
            frame[0][0] = 0.5;
            frame
        };
        let mut fx = PropBursts::default();
        let room = fx.running.capacity();
        for _ in 0..PROP_BURSTS + 8 {
            fx.fire((1, 0), 7, [0.5, 0.3], [125.0, 0.0], true);
        }
        assert_eq!(fx.running.len(), PROP_BURSTS);
        assert_eq!(fx.running.capacity(), room);
        assert!(fx.running.iter().all(|b| (0.35..=0.5).contains(&b.left)));
        fx.clear();
        fx.fire((1, 0), 7, [0.5, 0.3], [125.0, 0.0], true);
        fx.fire((1, 1), 8, [0.5, 0.0], [30.0, 0.0], false);
        let mut born = [0usize; 2];
        let mut lasted = [0usize; 2];
        for frame in 0..60 {
            let x = frame as f32;
            fx.step(
                1.0 / 60.0,
                |record, _| {
                    assert_eq!(record, 1);
                    Some(crate::props::Seat {
                        now: at(x),
                        stood: at(-1.0),
                        velocity: [x + 1.0, 0.0, 0.0],
                    })
                },
                |births| {
                    let which = births.emitter - 7;
                    born[which] += births.count;
                    lasted[which] = frame + 1;
                    let (place, carried) = [(x, x + 1.0), (-1.0, 1.0)][which];
                    assert_eq!(births.frame, at(place));
                    assert_eq!(births.carried, [carried, 0.0, 0.0]);
                },
            );
        }
        assert!(fx.is_empty());
        assert!((44..=63).contains(&born[0]), "{born:?}");
        assert!((21..=31).contains(&lasted[0]), "{lasted:?}");
        assert!((15..=16).contains(&born[1]), "{born:?}");
        // The door gone at its 0.1 s: no more of its glass.
        fx.fire((2, 0), 9, [0.5, 0.0], [30.0, 0.0], true);
        let mut glass = 0;
        for frame in 0..30 {
            fx.step(
                1.0 / 60.0,
                |_, _| {
                    (frame < 6).then_some(crate::props::Seat {
                        now: at(0.0),
                        stood: at(0.0),
                        velocity: [0.0; 3],
                    })
                },
                |births| glass += births.count,
            );
        }
        assert!((3..=4).contains(&glass), "{glass}");
        assert!(fx.is_empty());
    }

    /// The two groups as `GLOBALB.BUN` has them, and the props that name
    /// them in `L4RA.BUN`.
    #[test]
    fn the_props_effects_are_the_originals() {
        let (Ok(globalb), Ok(l4ra)) = (
            std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN"),
            std::fs::read("../nfsu2/TRACKS/L4RA.BUN"),
        ) else {
            return;
        };
        let models = crate::smokeables::parse_models(&l4ra).unwrap();
        let of = |name: &str| {
            let model = models.iter().find(|model| model.name == name).unwrap();
            (model.torn_effect, model.struck_effect)
        };
        let hash = crate::car_materials::bstring_hash;
        let (water, glass) = (hash("BARREL_WATERA"), hash("GLASSWALLA"));
        assert_eq!(of("ZCS_Barrel_A"), (0, water));
        assert_eq!(of("ZCS_WaterBarrel").0, water);
        assert_eq!(of("ZCS_XO_GreenHDoor_00"), (0, glass));
        assert_eq!(of("ZCS_GarbageCanD"), (0, 0));
        let definitions = crate::world_effects::parse_definitions(&globalb);
        let emitter = |group: u32| {
            let mut found = definitions.iter().filter(|d| d.group_hash == group);
            let definition = found.next().expect("defined");
            assert!(found.next().is_none());
            (
                definition.texture_name.clone(),
                crate::world_effects::Emitter::from_definition(definition),
            )
        };
        let (texture, spray) = emitter(water);
        assert_eq!(texture, "DUSTA_CS");
        assert_eq!((spray.duration, spray.rate[0]), ([0.5, 0.3], 125.0));
        assert_eq!(
            (spray.life[0], spray.speed[0], spray.gravity),
            (2.0, 8.0, 10.0)
        );
        assert!(!spray.always, "Particle System Off stops it");
        let (texture, panes) = emitter(glass);
        assert_eq!(texture, "XETT_GLASSB");
        assert_eq!((panes.duration[0], panes.rate[0]), (0.5, 30.0));
        let (packs, _) = crate::region_cook::load_global_texture_packs("../nfsu2");
        for name in ["DUSTA_CS", "XETT_GLASSB"] {
            assert!(
                crate::world_texture_decode::find_in_packs(&packs, hash(name)).is_some(),
                "{name}"
            );
        }
    }

    /// Two cars: smoke and sparks on a hard hit, nothing on a scrape (the
    /// car's scrape group is empty); props of metal spark nothing; wood
    /// splinters; the road under the hull scrapes from 5 m/s.
    #[test]
    fn the_surfaces_decide() {
        assert!(contact(28, 28, 0.0, 30.0, 0.0).is_empty());
        let hit = contact(28, 28, 12.5, 0.0, 0.0);
        assert_eq!((hit[0].group, hit[0].t), ("XECI_CAR", 0.5));
        assert!(contact(28, 26, 30.0, 40.0, 0.0).is_empty(), "METAL");
        assert_eq!(contact(28, 17, 5.0, 0.0, 0.0)[0].group, "XECS_WOOD_WALL");
        let hull = contact(28, 1, 0.0, 6.0, 0.0);
        assert_eq!(
            (hull[0].kind, hull[0].group),
            (Kind::Scrape, "XECS_SOLID_WALL")
        );
    }

    /// The bottom-out wants three wheels down and a full-bump sum past 1
    /// on the road, full at 2; dirt has its own, walls none.
    #[test]
    fn the_bottom_out_on_its_surface() {
        assert_eq!(bottom_out(2, 1, 2.0), None);
        assert_eq!(bottom_out(3, 1, 1.0), None);
        let road = bottom_out(4, 1, 1.5).unwrap();
        assert_eq!((road.group, road.t), ("XEBO_ROAD", 0.5));
        assert_eq!(bottom_out(4, 8, 3.0).unwrap().group, "XEBO_DIRT");
        assert_eq!(bottom_out(4, 20, 3.0), None);
    }

    /// A burst's births: about `1 + floor(10 t)` at a rate of 0, `1 +
    /// floor(100 t)` at a steady 100; in f32 the budget's last interval can
    /// fall just short (t = 1 gives 10, not 11).
    #[test]
    fn a_burst_births_as_0x491e50() {
        let mut half = || 0.5;
        assert_eq!(births(0.0, 0.0, 1.0, &mut half), 10);
        assert_eq!(births(0.0, 0.0, 0.25, &mut half), 3);
        assert_eq!(births(0.0, 0.0, 0.0, &mut half), 1);
        assert_eq!(births(100.0, 0.0, 0.5, &mut half), 51);
        // A share draws the rate between rate (1 - share) and rate.
        let mut low = || 0.0;
        assert_eq!(births(100.0, 0.5, 0.5, &mut low), 25);
    }

    /// The rear axle's middle, attachment 2.
    #[test]
    fn the_attachments() {
        let wheels = [
            [1.3, 0.7, -0.2],
            [1.3, -0.7, -0.2],
            [-1.2, -0.7, -0.25],
            [-1.2, 0.7, -0.25],
        ];
        assert_eq!(attachment(2, wheels), [-1.2, 0.0, -0.25]);
        assert_eq!(attachment(0, wheels), [0.0; 3]);
        assert_eq!(attachment(5, wheels), wheels[0]);
    }

    /// A frame at 30 fps holds two ticks, at 60 one, at 90 two in three;
    /// a car's four steps' scrapes keep two, evenly; fewer keep all.
    #[test]
    fn a_scrape_fires_sixty_times_a_second() {
        let mut clock = ScrapeClock::default();
        let thirty: Vec<usize> = (0..30).map(|_| clock.ticks(1.0 / 30.0)).collect();
        assert_eq!(thirty.iter().sum::<usize>(), 60, "{thirty:?}");
        assert!(thirty.iter().all(|&n| n == 2 || n == 1 || n == 3));
        let mut clock = ScrapeClock::default();
        let ninety: usize = (0..90).map(|_| clock.ticks(1.0 / 90.0)).sum();
        assert!((59..=61).contains(&ninety), "{ninety}");
        let mut clock = ScrapeClock::default();
        assert_eq!(clock.ticks(0.0), 0);
        let kept: Vec<usize> = (0..4).filter(|&i| scrape_kept(i, 4, 2)).collect();
        assert_eq!(kept, [1, 3]);
        assert!((0..1).all(|i| scrape_kept(i, 1, 2)));
        assert!(!(0..3).any(|i| scrape_kept(i, 3, 0)));
    }
}
