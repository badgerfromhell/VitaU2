//! The player's car against a LAN player's that lands inside it (item 203):
//! the host's check that no push of the contact between the cars throws a
//! car off the ground or through a wall. Tests only.
//!
//! **What the original does.** A LAN player's car is a car body as any other
//! here (`0x7A2470`, `car_contact`): no rule of the pair asks who drives it.
//! It is moved to its snapshots (`0x5F8810`) before the world's step, and
//! where it then stands inside another car the pair's overlap answers it
//! (`0x5B42F0`): the two set apart along the line between their centres, in
//! at most twenty tries growing to 1.55 m, **the height of each held to
//! 0.15 m** (`0x7A189C`), and one response at their own velocities, never
//! at the speed the snapshots moved the car. Its only leave to pass through
//! is a reset's ghost or a race over (`0x5AEEA0`). The walls answer the push
//! in the same step (`ContactWorld::settle`).
//!
//! Two consoles here, each with its own player as the runtime runs it
//! (`player_physics`' stock 240SX, two steps of 1/120 s a frame,
//! `chassis_contact` against the road and the walls, then the pair) and the
//! other's car on its snapshots (`net_remote_car`), 20 a second and late by
//! the link. Neither has heard of the other when the race finds them one
//! inside the other: the worst a stall of the link can leave.

use crate::car_contact::{self, Pair};
use crate::car_hull::Mat;
use crate::chassis_contact::{CarState, ContactWorld, EventBudget, PortBody};
use crate::lan_bridge::{axes_of_quat, quat_of_axes};
use crate::net_remote_car::{Pose, RemoteCar, State};
use crate::player_sweep::PlayerCar;
use crate::region_geometry::PhysicsTri;
use crate::test_track::Mode;
use crate::vita_vehicle::{self, DriveInput, VehicleConfig, VehicleState};

type P = [f32; 3];

const FRAME: f32 = 1.0 / 60.0;
const STEPS: usize = 2;
/// The walls' distance from the road's middle, m.
const WALL: f32 = 6.0;
/// The race watched after the landing, frames.
const FRAMES: u32 = 90;

/// What stands at the road's sides.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Wall {
    /// The world's, facing the road.
    World,
    /// A race barrier's, two-sided (its group).
    Barrier,
    /// One of the port's drawn walls, two-sided (ours).
    Drawn,
}

/// A road at height 0 between two walls 5 m tall, along x.
fn street(wall: Wall) -> Vec<PhysicsTri> {
    let mut out = Vec::new();
    let mut quad = |corners: [P; 4], wall: Option<Wall>| {
        let make = |p: [P; 3]| PhysicsTri {
            p,
            original_collision: wall != Some(Wall::Drawn),
            body_collision: wall.is_some(),
            collision_flags: 0x1001,
            collision_surface: if wall == Some(Wall::Barrier) { 1 } else { 0 },
            ..PhysicsTri::inert()
        };
        let [a, b, c, e] = corners;
        out.push(make([a, b, c]));
        out.push(make([a, c, e]));
    };
    for k in -10..20 {
        let (x0, x1) = (k as f32 * 10.0, k as f32 * 10.0 + 10.0);
        let (y0, y1) = (-30.0, 30.0);
        quad(
            [[x0, y0, 0.0], [x1, y0, 0.0], [x1, y1, 0.0], [x0, y1, 0.0]],
            None,
        );
        for y in [-WALL, WALL] {
            // Facing the road.
            let (a, b) = if y > 0.0 { (x1, x0) } else { (x0, x1) };
            quad(
                [[a, y, -1.0], [a, y, 4.0], [b, y, 4.0], [b, y, -1.0]],
                Some(wall),
            );
        }
    }
    out
}

/// The street's triangles under a box.
fn under(street: &[PhysicsTri], low: [f32; 2], high: [f32; 2], out: &mut Vec<usize>) {
    out.clear();
    out.extend((0..street.len()).filter(|&k| {
        let p = &street[k].p;
        (0..2).all(|h| p.iter().any(|v| v[h] <= high[h]) && p.iter().any(|v| v[h] >= low[h]))
    }));
}

/// The player's car as `main.rs` runs it.
struct Player {
    vehicle: VehicleState,
    config: VehicleConfig,
    position: [f32; 2],
    ground_offset: f32,
    world: ContactWorld,
    previous_wheels: usize,
}

impl Player {
    fn body(&self) -> PortBody {
        let velocity = self.vehicle.origin_velocity(self.config.yaw_centre());
        PortBody {
            origin: [
                self.position[0],
                self.position[1],
                self.vehicle.z + self.ground_offset,
            ],
            heading: self.vehicle.heading,
            pitch: self.vehicle.pitch,
            roll: self.vehicle.roll,
            yaw_rate: self.vehicle.yaw_rate,
            pitch_rate: self.vehicle.pitch_rate,
            roll_rate: self.vehicle.roll_rate,
            origin_velocity: [velocity[0], velocity[1], self.vehicle.vertical_speed],
            wheels_in_contact: self.vehicle.wheels_in_contact(),
            previous_contacts: self.previous_wheels,
        }
    }

    fn take(&mut self, body: &PortBody) {
        self.position = [body.origin[0], body.origin[1]];
        let vehicle = &mut self.vehicle;
        vehicle.z = body.origin[2] - self.ground_offset;
        vehicle.heading = body.heading;
        vehicle.pitch = body.pitch;
        vehicle.roll = body.roll;
        vehicle.yaw_rate = body.yaw_rate;
        vehicle.pitch_rate = body.pitch_rate;
        vehicle.roll_rate = body.roll_rate;
        self.go(body.origin_velocity);
    }

    /// Its velocity in the world.
    fn go(&mut self, velocity: P) {
        let centre = self.config.yaw_centre();
        let vehicle = &mut self.vehicle;
        let (sin, cos) = vehicle.heading.sin_cos();
        vehicle.longitudinal_speed = cos * velocity[0] + sin * velocity[1];
        vehicle.lateral_speed =
            (-sin * velocity[0] + cos * velocity[1]) + vehicle.yaw_rate * centre;
        vehicle.vertical_speed = velocity[2];
    }

    fn state(&self) -> CarState {
        self.body().car_state(self.world.rigid.cog)
    }

    /// A frame's two steps: the vehicle's physics, then the contact with
    /// the road and the walls.
    fn frame(&mut self, street: &[PhysicsTri]) {
        let h = FRAME / STEPS as f32;
        for _ in 0..STEPS {
            let start = self.body();
            self.world.begin_step(&start, h);
            let input = DriveInput::default();
            vita_vehicle::step(&mut self.vehicle, &self.config, input, [Some(0.0); 4], h);
            let velocity = self.vehicle.origin_velocity(self.config.yaw_centre());
            self.position[0] += velocity[0] * h;
            self.position[1] += velocity[1] * h;
            let body = self.body();
            let out = self.world.step(&body, street, &mut |low, high, _, out| {
                under(street, low, high, out)
            });
            self.world.take_impacts();
            if out.stats.events > 0 {
                self.take(&out.body);
            }
            self.previous_wheels = self.vehicle.wheels_in_contact();
        }
    }
}

/// A console: its player, the other's car and the pair of them.
struct Console {
    player: Player,
    remote: RemoteCar,
    /// The other's snapshots on their way, by when they arrive.
    coming: Vec<(f64, State)>,
    pair: Pair,
    /// Where the other's car was a frame ago.
    before: Option<CarState>,
    seed: u32,
    rest: f32,
    came: Came,
}

/// What came of a console's own car.
#[derive(Clone, Copy, Debug, Default)]
struct Came {
    /// Its origin's highest over its height at rest, and its fastest way
    /// up, where a hit left it: a fall after it is the world's.
    high: f32,
    up: f32,
    /// Its farthest from the road's middle where the world's step left it,
    /// and where the pair then did.
    wide: f32,
    pushed: f32,
    hits: u32,
    /// The farthest an overlap set it off in a frame, and in its last tenth
    /// of a second.
    push: f32,
    late_push: f32,
}

fn snapshot(ms: f64, state: &CarState) -> State {
    let axis = |k: usize| -> P { std::array::from_fn(|h| state.rotation[4 * k + h]) };
    State {
        time_ms: ms,
        position: state.position,
        rotation: quat_of_axes([axis(0), axis(1), axis(2)]),
        velocity: state.velocity,
        angular_velocity: state.omega,
    }
}

fn state_at(pose: &Pose) -> CarState {
    let axes = axes_of_quat(pose.rotation);
    let mut matrix: Mat = [0.0; 16];
    for (k, axis) in axes.iter().enumerate() {
        matrix[4 * k..4 * k + 3].copy_from_slice(axis);
    }
    matrix[15] = 1.0;
    car_contact::state_of(pose.position, matrix, pose.velocity, pose.angular_velocity)
}

impl Console {
    /// A car at rest on its springs at `y`, then set `up` over the road and
    /// going at `velocity`.
    fn new(car: &PlayerCar, world: &ContactWorld, street: &[PhysicsTri], at: P, yaw: f32) -> Self {
        let config = car.configs[&(Mode::Circuit as u8)].clone();
        let mut player = Player {
            vehicle: VehicleState::at(0.0, 0.0, config.idle_rpm),
            position: [0.0; 2],
            ground_offset: car.ground_offset,
            world: ContactWorld::new(world.shape.clone(), world.rigid),
            previous_wheels: 4,
            config,
        };
        for _ in 0..30 {
            player.position = [0.0; 2];
            player.frame(street);
        }
        let rest = player.vehicle.z;
        player.position = [at[0], at[1]];
        player.vehicle.z += at[2];
        player.vehicle.heading = yaw;
        player.world = ContactWorld::new(world.shape.clone(), world.rigid);
        Self {
            player,
            remote: RemoteCar::new(),
            coming: Vec::new(),
            pair: Pair::default(),
            before: None,
            seed: 1,
            rest,
            came: Came::default(),
        }
    }

    /// The frame ending at `ms`: its own car, then the other's, then the two.
    fn frame(&mut self, ms: f64, street: &[PhysicsTri], settles: bool) {
        let start = self.player.state();
        self.player.frame(street);
        self.came.wide = self.came.wide.max(self.player.position[1].abs());
        let end = self.player.state();
        let remote = &mut self.remote;
        self.coming.retain(|(arrives, state)| {
            let here = *arrives <= ms;
            if here {
                remote.push(*state);
            }
            !here
        });
        if let Some(pose) = self.remote.pose(ms) {
            self.meet(ms, start, end, state_at(&pose), settles.then_some(street));
        }
        self.came.pushed = self.came.pushed.max(self.player.position[1].abs());
    }

    fn meet(
        &mut self,
        ms: f64,
        start: CarState,
        end: CarState,
        there: CarState,
        settles: Option<&[PhysicsTri]>,
    ) {
        let wheels = self.player.vehicle.wheels_in_contact();
        let (shape, rigid) = (&self.player.world.shape, &self.player.world.rigid);
        let a = car_contact::Car {
            shape,
            rigid,
            start,
            end,
            grounded: wheels > 0,
            wheels: wheels as i32,
            allow_displacement: true,
            state38: 0,
            human: true,
        };
        let b = car_contact::Car {
            start: self.before.unwrap_or(there),
            end: there,
            grounded: true,
            wheels: 4,
            human: false,
            ..a
        };
        self.before = Some(there);
        if !car_contact::near(&a, &b) {
            return;
        }
        let now = (ms / 1000.0 * f64::from(car_contact::TICKS_PER_SECOND)) as u32;
        let hit = car_contact::step(&a, &b, &mut self.pair, FRAME, now, &mut self.seed, [0.0; 3]);
        let Some(hit) = hit else {
            return;
        };
        let mut body =
            PortBody::from_car_state(&hit.a, rigid.cog, wheels, self.player.previous_wheels);
        if let Some(street) = settles.filter(|_| hit.displaced) {
            let gather = &mut |low: [f32; 2], high: [f32; 2], _: bool, out: &mut Vec<usize>| {
                under(street, low, high, out)
            };
            let budget = &mut EventBudget::frame();
            let world = &mut self.player.world;
            body = world.settle(&end, &body, street, gather, budget).body;
            world.take_impacts();
        }
        self.came.hits += 1;
        if hit.displaced {
            let off: P = std::array::from_fn(|h| hit.a.position[h] - end.position[h]);
            let off = off.iter().map(|v| v * v).sum::<f32>().sqrt();
            self.came.push = self.came.push.max(off);
            if ms > f64::from(FRAMES - 6) * 1000.0 / 60.0 {
                self.came.late_push = self.came.late_push.max(off);
            }
        }
        let was = self.player.vehicle.vertical_speed;
        self.player.take(&body);
        let now = self.player.vehicle.vertical_speed;
        self.came.high = self.came.high.max(self.player.vehicle.z - self.rest);
        if now > was {
            self.came.up = self.came.up.max(now);
        }
        // `lan_race::Racer::ended`: struck to another velocity, its
        // snapshots blend from where the hit left it.
        let change: P = std::array::from_fn(|h| hit.b.velocity[h] - there.velocity[h]);
        if change.iter().map(|v| v * v).sum::<f32>()
            >= crate::lan_race::HIT_SPEED * crate::lan_race::HIT_SPEED
        {
            let left = snapshot(ms, &hit.b);
            self.remote.moved(
                ms,
                &Pose {
                    position: left.position,
                    rotation: left.rotation,
                    velocity: left.velocity,
                    angular_velocity: left.angular_velocity,
                },
            );
        }
        self.before = Some(hit.b);
    }
}

/// Where the other car is from the player's and how the two go.
#[derive(Clone, Copy, Debug)]
struct Landing {
    /// The player's place across the road and the speed of both along it.
    y: f32,
    speed: f32,
    offset: P,
    yaw: f32,
    /// The other's velocity past the player's.
    past: P,
    /// The link's delay each way, ms.
    late: f64,
    /// Whether each last had the other 7 m away, so that it snaps in.
    snapped: bool,
}

fn land(
    car: &PlayerCar,
    world: &ContactWorld,
    street: &[PhysicsTri],
    at: Landing,
    settles: bool,
) -> [Came; 2] {
    let mut consoles = [
        Console::new(car, world, street, [0.0, at.y, 0.0], 0.0),
        Console::new(
            car,
            world,
            street,
            [at.offset[0], at.y + at.offset[1], at.offset[2]],
            at.yaw,
        ),
    ];
    consoles[0].player.go([at.speed, 0.0, 0.0]);
    consoles[1]
        .player
        .go([at.speed + at.past[0], at.past[1], at.past[2]]);
    if at.snapped {
        for (k, ahead) in [(0, 7.0), (1, -7.0)] {
            let mut state = consoles[1 - k].player.state();
            state.position[0] += ahead;
            consoles[k].remote.push(snapshot(-200.0, &state));
        }
    }
    for frame in 0..FRAMES {
        let ms = f64::from(frame) * 1000.0 / 60.0;
        for console in &mut consoles {
            console.frame(ms, street, settles);
        }
        if frame % 3 == 0 {
            for k in 0..2 {
                let state = snapshot(ms, &consoles[1 - k].player.state());
                consoles[k].coming.push((ms + at.late, state));
            }
        }
    }
    consoles.map(|console| console.came)
}

/// The landings: over the player's length and width, on the road and falling
/// to it, along it and across, in the middle of the road and by its walls.
fn landings(dense: bool) -> Vec<Landing> {
    let (xs, ys): (&[f32], &[f32]) = if dense {
        (
            &[-3.0, -2.0, -1.0, -0.3, 0.0, 0.3, 1.0, 2.0, 3.0],
            &[-1.4, -0.8, -0.3, 0.0, 0.3, 0.8, 1.4],
        )
    } else {
        (&[-2.0, 0.0, 1.0], &[-0.8, 0.0, 0.3])
    };
    let mut out = Vec::new();
    for y in [0.0, WALL - 1.1, 1.1 - WALL] {
        for speed in [0.0, 30.0] {
            for &dx in xs {
                for &dy in ys {
                    for dz in [0.0, 0.4, 0.9] {
                        for yaw in [0.0, 0.8, 1.57f32] {
                            // The other between the walls too.
                            let half = yaw.sin().abs() * 2.3 + yaw.cos().abs() * 0.95;
                            if (y + dy).abs() + half > WALL {
                                continue;
                            }
                            for past in [
                                [0.0, 0.0, 0.0],
                                [0.0, 8.0, 0.0],
                                [0.0, -8.0, 0.0],
                                [15.0, 0.0, 0.0],
                                [0.0, 0.0, -4.0],
                            ] {
                                for (late, snapped) in [(20.0, false), (100.0, true)] {
                                    out.push(Landing {
                                        y,
                                        speed,
                                        offset: [dx, dy, dz],
                                        yaw,
                                        past,
                                        late,
                                        snapped,
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    out
}

/// Two cars on the road when one lands in the other stay on it: neither
/// rises over its rest by more, nor is sent up faster (m, m/s).
const ROAD: [f32; 2] = [1.0, 4.0];
/// One coming down on the other's roof, from as high as 0.9 m, may ride over
/// it (a car is 1.3 m tall) and is sent up no faster.
const ROOF: [f32; 2] = [2.5, 5.0];

fn sweep(dense: bool, wall: Wall, settles: bool) -> [[u32; 3]; 2] {
    let root = crate::racer_sweep::ROOT;
    let Ok(globalb) = std::fs::read(format!("{root}/nfsu2/GLOBAL/GLOBALB.BUN")) else {
        return [[0; 3]; 2];
    };
    let car = PlayerCar::load(&globalb, "240SX").expect("the 240SX");
    let world = crate::racer_sweep::contact_world(&globalb, "240SX").expect("its hull");
    let street = street(wall);
    // On the road, then from over it.
    let mut bad = [[0u32; 3]; 2];
    let mut worst = [[(0.0f32, None); 6]; 2];
    let mut count = [0; 2];
    let mut hits = 0;
    for landing in landings(dense) {
        let over = usize::from(landing.offset[2] > 0.0 || landing.past[2] != 0.0);
        let limits = if over == 1 { ROOF } else { ROAD };
        for (which, came) in land(&car, &world, &street, landing, settles)
            .into_iter()
            .enumerate()
        {
            count[over] += 1;
            hits += came.hits;
            let values = [
                came.high,
                came.up,
                came.wide,
                came.pushed,
                came.push,
                came.late_push,
            ];
            for (value, worst) in values.into_iter().zip(&mut worst[over]) {
                if value > worst.0 {
                    *worst = (value, Some((which, landing, came)));
                }
            }
            bad[over][0] += u32::from(came.high > limits[0]);
            bad[over][1] += u32::from(came.up > limits[1]);
            // Its centre past the wall after any step of the world's.
            bad[over][2] += u32::from(came.wide > WALL);
        }
    }
    println!("{wall:?}, settles {settles}: {count:?} cars, {hits} hits, bad {bad:?}");
    for (from, worst) in ["on the road", "from over it"].iter().zip(&worst) {
        for (name, worst) in ["high", "up", "wide", "pushed", "push", "late push"]
            .iter()
            .zip(worst)
        {
            println!("  {from}, {name}: {worst:?}");
        }
    }
    assert!(hits > 0);
    // Too high, too fast up, through a wall.
    bad
}

/// No landing throws a car or puts it through a wall of the world's.
#[test]
fn a_car_landed_in_is_neither_thrown_nor_put_through_a_wall() {
    assert_eq!(sweep(false, Wall::World, true), [[0; 3]; 2]);
}

/// Nor through a race barrier or one of the port's drawn walls.
#[test]
fn a_car_landed_in_is_not_put_through_a_two_sided_wall() {
    assert_eq!(sweep(false, Wall::Barrier, true), [[0; 3]; 2]);
    assert_eq!(sweep(false, Wall::Drawn, true), [[0; 3]; 2]);
}

/// What the world's answer to a push is for (`ContactWorld::settle`): set
/// off 1.4 m over a race barrier's line a car would stay beyond it, and one
/// pressed into a wall would be left in it for as long as the other's
/// console, told of it there, sees nothing to make way for.
#[test]
fn a_pushed_car_meets_the_wall_in_the_same_step() {
    let root = crate::racer_sweep::ROOT;
    let Ok(globalb) = std::fs::read(format!("{root}/nfsu2/GLOBAL/GLOBALB.BUN")) else {
        return;
    };
    let car = PlayerCar::load(&globalb, "240SX").expect("the 240SX");
    let world = crate::racer_sweep::contact_world(&globalb, "240SX").expect("its hull");
    let by_the_wall = |dx: f32, across: f32| Landing {
        y: WALL - 1.1,
        speed: 30.0,
        offset: [dx, -1.4, 0.0],
        yaw: 0.8,
        past: [0.0, across, 0.0],
        late: 20.0,
        snapped: false,
    };
    let barrier = street(Wall::Barrier);
    let over = |settles| land(&car, &world, &barrier, by_the_wall(-1.0, 8.0), settles)[0];
    assert!(over(false).wide > WALL + 1.0, "{:?}", over(false));
    assert!(over(true).wide < WALL - 0.7, "{:?}", over(true));
    let wall = street(Wall::World);
    let pressed = |settles| land(&car, &world, &wall, by_the_wall(0.0, 0.0), settles)[0];
    let (left, set) = (pressed(false), pressed(true));
    assert!(left.pushed > WALL - 0.1 && left.late_push > 0.9, "{left:?}");
    assert!(set.pushed < WALL - 0.6 && set.late_push < 0.4, "{set:?}");
}

/// The same, denser.
#[test]
#[ignore]
fn lan_landings_dense() {
    for wall in [Wall::World, Wall::Barrier, Wall::Drawn] {
        for settles in [false, true] {
            let bad = sweep(true, wall, settles);
            assert!(!settles || bad == [[0; 3]; 2], "{wall:?}: {bad:?}");
        }
    }
}
