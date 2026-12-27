//! A remote car between its snapshots: extrapolation and blending (item 203).
//!
//! The rules are `tools/research-net/REPORT.md`, Q4 "Remote cars". Each
//! console simulates only its own car; the others arrive as snapshots at
//! 20 Hz, stamped with the host's clock (`net_clock`), and are drawn
//! kinematically from them.
//!
//! **Extrapolation.** A snapshot is carried to the present along its own
//! velocity, acceleration and angular velocity, at most
//! [`EXTRAPOLATE_CAP_MS`] past its stamp; after that the car holds where the
//! cap left it, its velocities reported as zero. A stamp later than the
//! present is carried back the same way, to the same cap.
//!
//! **The acceleration** is not sent; it is the change of velocity from the
//! snapshot before, when the two are 20 to 250 ms apart (closer, the earlier
//! one's is kept; further, none), at most [`ACCEL_MAX`]. A car brought to
//! under 0.5 m/s by braking gets none, and a braking car's acceleration stops
//! where it would bring the car to rest, so a stop is never carried on into
//! reversing. Without it a turn is drawn wide: the blends below restart every
//! 50 ms, and a velocity that is only blended lags the turn, about 0.65 m
//! outside a 1.3 g corner against about 0.04 m with it.
//!
//! **Blending** is projective velocity blending (Curtiss Murphy, "Believable
//! Dead Reckoning for Networked Games", Game Engine Gems 2). When a new
//! snapshot is taken up, the pose and velocity being drawn at that moment are
//! kept as the start of a blend. Over [`BLEND_MS`], at the fraction `f` of
//! it, the velocity is blended from the drawn one to the snapshot's (carried
//! to the blend's start), the drawn pose is projected along that blended
//! velocity and the snapshot's acceleration, the snapshot is projected along
//! its own, and the two projections are lerped by `f`. The first frame is
//! the pose that was already on screen, so a correction never jumps, and at
//! `f = 1` the car is on the snapshot's path exactly. The rotation does the
//! same with the angular velocity, its two projections slerped by `f`,
//! always of unit length. When the two projections are more than [`SNAP_M`]
//! apart at the start, the car snaps to the snapshot's path instead. A
//! snapshot is taken up at the first [`RemoteCar::pose`] after its
//! [`RemoteCar::push`]; of several pushed in between, only the newest.
//!
//! **Moved.** The original's remote car is a car of the console's own: it is
//! struck by the others there, and what a hit left of its place and
//! velocity is where the next blend starts (`0x5F8D40`). So the caller says
//! where the car ended up ([`RemoteCar::moved`]) after a hit, and on every
//! frame its own mover carried it because the snapshots stopped
//! ([`RemoteCar::live`]).
//!
//! **The link** is the age of the newest snapshot: Live, then Lagging past
//! [`LAG_MS`] (the original's Bad Connection), then Lost past [`LOST_MS`]
//! (Disconnected).
//!
//! Quaternions are `x, y, z, w` and turn the car's frame into the world's;
//! the angular velocity is in the world's frame, rad/s. Times are ms on the
//! host's clock, distances metres, velocities m/s. Sums are done in f64.
//! Std only, no `crate::` imports, so the module tests on its own.

/// How long a correction is blended over, in milliseconds.
pub const BLEND_MS: f64 = 200.0;
/// A correction further than this, in metres, snaps instead of blending.
pub const SNAP_M: f32 = 5.0;
/// How far past its newest snapshot a car is extrapolated, in milliseconds.
pub const EXTRAPOLATE_CAP_MS: f64 = 300.0;
/// The newest snapshot older than this, in milliseconds: Lagging.
pub const LAG_MS: f64 = 1000.0;
/// The newest snapshot older than this, in milliseconds: Lost.
pub const LOST_MS: f64 = 5000.0;
/// The largest acceleration carried, m/s/s (about 3 g): a hard corner or
/// braking passes, a wall's stop does not.
pub const ACCEL_MAX: f64 = 30.0;

/// Snapshots closer than this keep the earlier one's acceleration (ms).
const ACCEL_MIN_GAP_MS: f64 = 20.0;
/// Snapshots further apart than this give no acceleration (ms).
const ACCEL_MAX_GAP_MS: f64 = 250.0;
/// Under this speed a braking car is taken as stopped (m/s).
const STILL_MPS: f64 = 0.5;

/// One snapshot of a remote car.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct State {
    /// When it was taken, on the host's clock (ms).
    pub time_ms: f64,
    pub position: [f32; 3],
    /// Quaternion `x, y, z, w`.
    pub rotation: [f32; 4],
    pub velocity: [f32; 3],
    /// rad/s, in the world's frame.
    pub angular_velocity: [f32; 3],
}

/// What to draw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub position: [f32; 3],
    /// Quaternion `x, y, z, w`, of unit length.
    pub rotation: [f32; 4],
    pub velocity: [f32; 3],
    pub angular_velocity: [f32; 3],
}

/// How fresh a remote car's snapshots are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    Live,
    Lagging,
    Lost,
}

type V3 = [f64; 3];
type Quat = [f64; 4];

/// A snapshot in f64, its rotation of unit length.
#[derive(Clone, Copy, Debug)]
struct Snap {
    time_ms: f64,
    pos: V3,
    rot: Quat,
    vel: V3,
    ang: V3,
    /// From the snapshot before.
    acc: V3,
    /// How long past `time_ms` the acceleration runs: the cap, or less where
    /// braking would bring the car to rest (ms).
    acc_ms: f64,
}

/// A pose in f64.
#[derive(Clone, Copy, Debug)]
struct Drawn {
    pos: V3,
    rot: Quat,
    vel: V3,
    ang: V3,
}

/// A blend under way: when it started and what was drawn then.
#[derive(Clone, Copy, Debug)]
struct Blend {
    start_ms: f64,
    from: Drawn,
}

/// One remote car.
#[derive(Clone, Debug, Default)]
pub struct RemoteCar {
    /// The snapshot being drawn, or blended to.
    target: Option<Snap>,
    blend: Option<Blend>,
    /// A newer snapshot not yet taken up.
    pending: Option<Snap>,
}

impl RemoteCar {
    pub fn new() -> Self {
        Self::default()
    }

    /// Takes a snapshot. False (and ignored) when not newer than the newest
    /// snapshot held, or when a value in it is not a number or its rotation
    /// has no length. The rotation is normalised.
    pub fn push(&mut self, state: State) -> bool {
        let prev = self.pending.or(self.target);
        if let Some(p) = prev {
            if !(state.time_ms > p.time_ms) {
                return false;
            }
        }
        let Some(mut snap) = Snap::from_state(&state) else {
            return false;
        };
        if let Some(p) = prev {
            snap.set_acceleration(&p);
        }
        self.pending = Some(snap);
        true
    }

    /// The pose to draw at host time `now_ms`; None before the first state.
    pub fn pose(&mut self, now_ms: f64) -> Option<Pose> {
        if let Some(next) = self.pending.take() {
            self.blend = match self.target {
                // The first snapshot is drawn as it is.
                None => None,
                Some(_) => {
                    let from = self.eval(now_ms);
                    let to = project(&next, now_ms);
                    if dist(from.pos, to.pos) > SNAP_M as f64 {
                        None
                    } else {
                        Some(Blend {
                            start_ms: now_ms,
                            from,
                        })
                    }
                }
            };
            self.target = Some(next);
        }
        self.target?;
        if let Some(b) = self.blend {
            if now_ms - b.start_ms >= BLEND_MS {
                self.blend = None;
            }
        }
        Some(self.eval(now_ms).to_pose())
    }

    /// Lagging past [`LAG_MS`] since the newest state's time, Lost past
    /// [`LOST_MS`]; Lost before the first state.
    pub fn link(&self, now_ms: f64) -> Link {
        let Some(newest) = self.pending.or(self.target) else {
            return Link::Lost;
        };
        let age = now_ms - newest.time_ms;
        if age > LOST_MS {
            Link::Lost
        } else if age > LAG_MS {
            Link::Lagging
        } else {
            Link::Live
        }
    }

    /// Whether the newest snapshot still carries the car: at most
    /// [`EXTRAPOLATE_CAP_MS`] old, past which the console's own mover does
    /// (`0x5F8AF0`: no node left alive).
    pub fn live(&self, now_ms: f64) -> bool {
        self.newest_ms()
            .is_some_and(|t| now_ms - t <= EXTRAPOLATE_CAP_MS)
    }

    /// The car is at `pose` at `now_ms`, not where the snapshots had it: the
    /// next poses blend from there. Nothing before the first state, or with
    /// a value that is not a number.
    pub fn moved(&mut self, now_ms: f64, pose: &Pose) {
        if self.target.is_none() {
            return;
        }
        let state = State {
            time_ms: now_ms,
            position: pose.position,
            rotation: pose.rotation,
            velocity: pose.velocity,
            angular_velocity: pose.angular_velocity,
        };
        if let Some(at) = Snap::from_state(&state) {
            self.blend = Some(Blend {
                start_ms: now_ms,
                from: Drawn {
                    pos: at.pos,
                    rot: at.rot,
                    vel: at.vel,
                    ang: at.ang,
                },
            });
        }
    }

    /// The newest snapshot's time, taken up or not.
    pub fn newest_ms(&self) -> Option<f64> {
        self.pending.or(self.target).map(|s| s.time_ms)
    }

    /// What is drawn at `now_ms` from the target and the blend under way.
    /// Needs a target.
    fn eval(&self, now_ms: f64) -> Drawn {
        let target = self.target.expect("a remote car's pose without a snapshot");
        let to = project(&target, now_ms);
        let Some(b) = self.blend else {
            return to;
        };
        let tau_ms = (now_ms - b.start_ms).max(0.0);
        let f = (tau_ms / BLEND_MS).min(1.0);
        if f >= 1.0 {
            return to;
        }
        let tau = tau_ms / 1000.0;
        // How much of tau the snapshot's acceleration still runs.
        let ta = tau_ms.min((target.time_ms + target.acc_ms - b.start_ms).max(0.0)) / 1000.0;
        // Murphy's drawn projection, P0' + Vb t + A t^2 / 2. Vb heads for the
        // snapshot's velocity at the blend's start even when its path already
        // holds, so the lerp below stays continuous.
        let vb = lerp3(b.from.vel, target.velocity_at(b.start_ms), f);
        let wb = lerp3(b.from.ang, target.ang, f);
        let drawn_pos = add3(
            add3(b.from.pos, scale3(vb, tau)),
            scale3(target.acc, ta * tau - 0.5 * ta * ta),
        );
        let drawn_rot = integrate(b.from.rot, wb, tau);
        Drawn {
            pos: lerp3(drawn_pos, to.pos, f),
            rot: slerp(drawn_rot, to.rot, f),
            // The drawn velocity carried by the acceleration too, else it
            // lags a turn; while both paths move this is Murphy's Vb + A t.
            vel: lerp3(add3(b.from.vel, scale3(target.acc, ta)), to.vel, f),
            ang: lerp3(b.from.ang, to.ang, f),
        }
    }
}

impl Snap {
    fn from_state(s: &State) -> Option<Snap> {
        let finite = s.time_ms.is_finite()
            && s.position.iter().all(|v| v.is_finite())
            && s.rotation.iter().all(|v| v.is_finite())
            && s.velocity.iter().all(|v| v.is_finite())
            && s.angular_velocity.iter().all(|v| v.is_finite());
        if !finite {
            return None;
        }
        let rot = normalise(s.rotation.map(f64::from))?;
        Some(Snap {
            time_ms: s.time_ms,
            pos: s.position.map(f64::from),
            rot,
            vel: s.velocity.map(f64::from),
            ang: s.angular_velocity.map(f64::from),
            acc: [0.0; 3],
            acc_ms: EXTRAPOLATE_CAP_MS,
        })
    }

    /// The acceleration from the snapshot before, `prev`, and how long it
    /// runs.
    fn set_acceleration(&mut self, prev: &Snap) {
        let gap_ms = self.time_ms - prev.time_ms;
        let mut acc = if gap_ms < ACCEL_MIN_GAP_MS {
            prev.acc
        } else if gap_ms > ACCEL_MAX_GAP_MS {
            [0.0; 3]
        } else {
            let k = 1000.0 / gap_ms;
            [
                (self.vel[0] - prev.vel[0]) * k,
                (self.vel[1] - prev.vel[1]) * k,
                (self.vel[2] - prev.vel[2]) * k,
            ]
        };
        let size = len3(acc);
        if size > ACCEL_MAX {
            acc = scale3(acc, ACCEL_MAX / size);
        }
        // Braked to a stop: no braking carried on into reversing.
        if len3(self.vel) < STILL_MPS && dot3(acc, prev.vel) < 0.0 {
            acc = [0.0; 3];
        }
        self.acc = acc;
        // Braking runs until the speed along the velocity reaches 0.
        let along = dot3(acc, self.vel);
        self.acc_ms = if along < 0.0 {
            (1000.0 * dot3(self.vel, self.vel) / -along).min(EXTRAPOLATE_CAP_MS)
        } else {
            EXTRAPOLATE_CAP_MS
        };
    }

    /// The velocity at `at_ms` on this snapshot's path, never held.
    fn velocity_at(&self, at_ms: f64) -> V3 {
        let age_ms = (at_ms - self.time_ms).clamp(-EXTRAPOLATE_CAP_MS, EXTRAPOLATE_CAP_MS);
        add3(self.vel, scale3(self.acc, age_ms.min(self.acc_ms) / 1000.0))
    }
}

impl Drawn {
    fn to_pose(self) -> Pose {
        Pose {
            position: self.pos.map(|v| v as f32),
            rotation: self.rot.map(|v| v as f32),
            velocity: self.vel.map(|v| v as f32),
            angular_velocity: self.ang.map(|v| v as f32),
        }
    }
}

/// A snapshot carried to `now_ms` along its velocities and acceleration, to
/// the cap either way; past the cap ahead it holds, its velocities zero.
fn project(s: &Snap, now_ms: f64) -> Drawn {
    let age_ms = now_ms - s.time_ms;
    let held = age_ms > EXTRAPOLATE_CAP_MS;
    let a_ms = age_ms.clamp(-EXTRAPOLATE_CAP_MS, EXTRAPOLATE_CAP_MS);
    let a = a_ms / 1000.0;
    // The acceleration for ta, then the velocity it left for the rest.
    let ta = a_ms.min(s.acc_ms) / 1000.0;
    Drawn {
        pos: add3(
            add3(s.pos, scale3(s.vel, a)),
            scale3(s.acc, ta * a - 0.5 * ta * ta),
        ),
        rot: integrate(s.rot, s.ang, a),
        vel: if held {
            [0.0; 3]
        } else {
            add3(s.vel, scale3(s.acc, ta))
        },
        ang: if held { [0.0; 3] } else { s.ang },
    }
}

fn add3(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn scale3(a: V3, k: f64) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}

fn dot3(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn len3(a: V3) -> f64 {
    dot3(a, a).sqrt()
}

fn lerp3(a: V3, b: V3, f: f64) -> V3 {
    [
        a[0] + (b[0] - a[0]) * f,
        a[1] + (b[1] - a[1]) * f,
        a[2] + (b[2] - a[2]) * f,
    ]
}

fn dist(a: V3, b: V3) -> f64 {
    len3([a[0] - b[0], a[1] - b[1], a[2] - b[2]])
}

/// `q` of unit length; None when it has none.
fn normalise(q: Quat) -> Option<Quat> {
    let n = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    if !(n > 1e-12) || !n.is_finite() {
        return None;
    }
    Some([q[0] / n, q[1] / n, q[2] / n, q[3] / n])
}

/// The Hamilton product `a b`.
fn mul(a: Quat, b: Quat) -> Quat {
    let [ax, ay, az, aw] = a;
    let [bx, by, bz, bw] = b;
    [
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
        aw * bw - ax * bx - ay * by - az * bz,
    ]
}

/// `q` turned for `dt` seconds at the world-frame angular velocity `w`: the
/// turn's quaternion on the left. Exact for a constant `w`.
fn integrate(q: Quat, w: V3, dt: f64) -> Quat {
    let rate = len3(w);
    let angle = rate * dt;
    if angle.abs() < 1e-12 {
        return q;
    }
    let s = (0.5 * angle).sin() / rate;
    let turn = [w[0] * s, w[1] * s, w[2] * s, (0.5 * angle).cos()];
    normalise(mul(turn, q)).unwrap_or(q)
}

/// From `a` to `b` by `f` the short way round, of unit length; `a` at 0 and
/// `b` at 1 exactly.
fn slerp(a: Quat, b: Quat, f: f64) -> Quat {
    if f <= 0.0 {
        return a;
    }
    if f >= 1.0 {
        return b;
    }
    let mut dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];
    let mut b = b;
    if dot < 0.0 {
        dot = -dot;
        b = [-b[0], -b[1], -b[2], -b[3]];
    }
    let (ka, kb) = if dot > 0.9995 {
        // Nearly the same: nlerp, normalised below.
        (1.0 - f, f)
    } else {
        let theta = dot.min(1.0).acos();
        let s = theta.sin();
        (((1.0 - f) * theta).sin() / s, (f * theta).sin() / s)
    };
    let q = [
        a[0] * ka + b[0] * kb,
        a[1] * ka + b[1] * kb,
        a[2] * ka + b[2] * kb,
        a[3] * ka + b[3] * kb,
    ];
    normalise(q).unwrap_or(a)
}

#[cfg(test)]
mod tests {
    use super::*;

    const IDENTITY: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
    /// A 60 Hz frame, ms.
    const FRAME: f64 = 1000.0 / 60.0;

    fn state(t: f64, p: [f32; 3], v: [f32; 3]) -> State {
        State {
            time_ms: t,
            position: p,
            rotation: IDENTITY,
            velocity: v,
            angular_velocity: [0.0; 3],
        }
    }

    /// `p0 + v t + a t^2 / 2`, t in ms.
    fn path(p0: [f32; 3], v: [f32; 3], a: [f64; 3], t_ms: f64) -> [f32; 3] {
        let s = t_ms / 1000.0;
        [0, 1, 2].map(|i| (p0[i] as f64 + v[i] as f64 * s + 0.5 * a[i] * s * s) as f32)
    }

    fn along(p0: [f32; 3], v: [f32; 3], t_ms: f64) -> [f32; 3] {
        path(p0, v, [0.0; 3], t_ms)
    }

    fn gap(a: [f32; 3], b: [f32; 3]) -> f32 {
        let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
        (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
    }

    fn length(q: [f32; 4]) -> f32 {
        (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt()
    }

    /// The angle between two rotations, radians; well conditioned near 0.
    fn angle(a: [f32; 4], b: [f32; 4]) -> f64 {
        let d = |s: f64| {
            (0..4)
                .map(|i| (a[i] as f64 - s * b[i] as f64).powi(2))
                .sum::<f64>()
                .sqrt()
        };
        4.0 * (0.5 * d(1.0).min(d(-1.0))).min(1.0).asin()
    }

    fn yaw(y: f64) -> [f32; 4] {
        [0.0, 0.0, (0.5 * y).sin() as f32, (0.5 * y).cos() as f32]
    }

    #[test]
    fn nothing_before_the_first_state() {
        let mut car = RemoteCar::new();
        assert_eq!(car.pose(0.0), None);
        assert_eq!(car.link(0.0), Link::Lost);
        assert_eq!(car.newest_ms(), None);
    }

    /// `0x5F8AF0`: the newest snapshot carries the car for the cap's 300 ms,
    /// no longer.
    #[test]
    fn a_car_is_live_until_its_newest_snapshot_is_old() {
        let mut car = RemoteCar::new();
        assert!(!car.live(0.0));
        car.push(state(1000.0, [0.0; 3], [10.0, 0.0, 0.0]));
        assert!(car.live(1000.0 + EXTRAPOLATE_CAP_MS));
        assert!(!car.live(1001.0 + EXTRAPOLATE_CAP_MS));
        car.push(state(1500.0, [5.0, 0.0, 0.0], [10.0, 0.0, 0.0]));
        assert!(car.live(1600.0));
    }

    /// `0x5F8D40`: a hit's car goes on from where the hit left it and comes
    /// back to its snapshots without a step.
    #[test]
    fn a_moved_car_blends_back_from_where_it_was_put() {
        let v = [20.0, 0.0, 0.0];
        let mut car = RemoteCar::new();
        car.moved(
            0.0,
            &Pose {
                position: [9.0; 3],
                rotation: IDENTITY,
                velocity: [0.0; 3],
                angular_velocity: [0.0; 3],
            },
        );
        assert_eq!(car.pose(0.0), None, "nothing before the first state");
        let mut now = 1000.0;
        for k in 0..20 {
            let t = 1000.0 + 50.0 * k as f64;
            car.push(state(t, along([0.0; 3], v, t - 1000.0), v));
            now = t;
            car.pose(now);
        }
        // Struck 0.8 m to the side at 4 m/s across.
        let at = car.pose(now).unwrap();
        let hit = Pose {
            position: [at.position[0], at.position[1] + 0.8, at.position[2]],
            velocity: [18.0, 4.0, 0.0],
            ..at
        };
        car.moved(now, &hit);
        let after = car.pose(now + 1.0).unwrap();
        assert!((after.position[1] - hit.position[1]).abs() < 0.05);
        assert!((after.velocity[1] - 4.0).abs() < 0.3);
        let mut last = after.position;
        for k in 1..60 {
            let t = now + FRAME * k as f64;
            if k % 3 == 0 {
                car.push(state(t, along([0.0; 3], v, t - 1000.0), v));
            }
            let drawn = car.pose(t).unwrap();
            assert!(gap(drawn.position, last) < 1.0, "{k}: a step");
            last = drawn.position;
        }
        let t = now + FRAME * 59.0;
        assert!(gap(last, along([0.0; 3], v, t - 1000.0)) < 0.1);
        car.moved(f64::NAN, &hit);
    }

    #[test]
    fn constant_velocity_is_exact() {
        // Snapshots every 50 ms on one straight line; frames every 16 ms at
        // 100 to 150 ms past the newest, as latency would leave them.
        let p0 = [1200.0, -340.0, 12.0];
        let v = [31.0, -7.5, 0.4];
        let mut car = RemoteCar::new();
        let mut worst = 0.0f32;
        for k in 0..60 {
            let t = 1000.0 + 50.0 * k as f64;
            assert!(car.push(state(t, along(p0, v, t), v)));
            for j in 0..4 {
                let now = t + 100.0 + 16.0 * j as f64;
                let pose = car.pose(now).unwrap();
                worst = worst.max(gap(pose.position, along(p0, v, now)));
                assert_eq!(pose.velocity, v);
            }
        }
        // f32 positions near 1.2 km hold about 0.1 mm.
        assert!(worst < 5e-4, "{worst} m off a straight line");
    }

    #[test]
    fn constant_acceleration_is_exact() {
        // Braking at 6 m/s/s from 45 m/s on a diagonal; snapshots every
        // 50 ms arriving 100 ms late. The first snapshot has no acceleration;
        // once the blends have settled the car is on the true path.
        let v0 = [36.0f32, 27.0, 0.0];
        let acc = [-4.8, -3.6, 0.0];
        let truth = |t: f64| {
            let s = t / 1000.0;
            let v = [0, 1, 2].map(|i| (v0[i] as f64 + acc[i] * s) as f32);
            (path([0.0; 3], v0, acc, t), v)
        };
        let mut car = RemoteCar::new();
        let (mut next, mut now) = (0.0, 100.0);
        while now < 5000.0 {
            while next + 100.0 <= now {
                let (p, v) = truth(next);
                car.push(state(next, p, v));
                next += 50.0;
            }
            let pose = car.pose(now).unwrap();
            if now > 1500.0 {
                let (p, v) = truth(now);
                assert!(gap(pose.position, p) < 2e-3, "at {now}");
                assert!(gap(pose.velocity, v) < 1e-3, "at {now}");
            }
            now += FRAME;
        }
    }

    #[test]
    fn a_correction_never_jumps() {
        // At 20 m/s along x, snapshots every 50 ms, 100 ms late. From one
        // snapshot on, the line is 1 m to the side. The first frame after it
        // is the frame the old path would have drawn; no frame moves sideways
        // more than the 1 m over the blend's 200 ms allows, or past the new
        // line; along x the speed never changes.
        let v = [20.0, 0.0, 0.0];
        let mut car = RemoteCar::new();
        let (mut next, mut now) = (0.0, 100.0);
        let switch = 1000.0;
        let mut prev: Option<Pose> = None;
        while now < 3000.0 {
            let mut corrected_now = false;
            while next + 100.0 <= now {
                let side = if next >= switch { 1.0 } else { 0.0 };
                let p = along([0.0, side, 0.0], v, next);
                if next == switch {
                    let mut ghost = car.clone();
                    let unchanged = ghost.pose(now).unwrap();
                    car.push(state(next, p, v));
                    let first = car.clone().pose(now).unwrap();
                    assert!(gap(first.position, unchanged.position) < 1e-4);
                    corrected_now = true;
                } else {
                    car.push(state(next, p, v));
                }
                next += 50.0;
            }
            let pose = car.pose(now).unwrap();
            if let Some(prev) = prev {
                let step_x = pose.position[0] - prev.position[0];
                let step_y = pose.position[1] - prev.position[1];
                assert!((step_x - 20.0 * FRAME as f32 / 1000.0).abs() < 1e-3);
                let most = (1.0 / 0.2 * FRAME / 1000.0) as f32 + 1e-4;
                assert!((0.0..=most).contains(&step_y) || step_y.abs() < 1e-5);
                assert!(pose.position[1] <= 1.0 + 1e-5);
                if corrected_now {
                    assert!(step_y.abs() < 1e-5);
                }
            }
            prev = Some(pose);
            now += FRAME;
        }
        assert!((prev.unwrap().position[1] - 1.0).abs() < 1e-3);
    }

    #[test]
    fn on_the_new_path_after_the_blend() {
        // 20 m/s, then a snapshot at 19 m/s turning: (-1, 1) m/s in 50 ms,
        // an acceleration of (-20, 20). After the blend the car is on that
        // snapshot's path exactly; halfway it is on neither.
        let mut car = RemoteCar::new();
        car.push(state(0.0, [0.0; 3], [20.0, 0.0, 0.0]));
        car.pose(40.0);
        let p = [1.2, 0.5, 0.0];
        let v = [19.0, 1.0, 0.0];
        let a = [-20.0, 20.0, 0.0];
        car.push(state(50.0, p, v));
        let first = car.clone().pose(100.0).unwrap();
        assert!(gap(first.position, [2.0, 0.0, 0.0]) < 1e-5);
        let mid = car.clone().pose(200.0).unwrap();
        assert!(gap(mid.position, path(p, v, a, 150.0)) > 0.1);
        car.pose(100.0); // The blend starts here.
        for now in [300.0, 320.0, 340.0] {
            let pose = car.pose(now).unwrap();
            let s = (now - 50.0) / 1000.0;
            assert!(gap(pose.position, path(p, v, a, now - 50.0)) < 1e-4);
            let vel = [19.0 - 20.0 * s as f32, 1.0 + 20.0 * s as f32, 0.0];
            assert!(gap(pose.velocity, vel) < 1e-4);
        }
    }

    #[test]
    fn snaps_past_five_metres() {
        let v = [10.0, 0.0, 0.0];
        let mut car = RemoteCar::new();
        car.push(state(0.0, [0.0; 3], v));
        car.pose(40.0);
        // 6 m to the side: snapped at once.
        car.push(state(50.0, [0.5, 6.0, 0.0], v));
        let pose = car.pose(60.0).unwrap();
        assert!(gap(pose.position, [0.6, 6.0, 0.0]) < 1e-5);
        // 4.9 m: blended, the first frame still the old path.
        let mut car = RemoteCar::new();
        car.push(state(0.0, [0.0; 3], v));
        car.pose(40.0);
        car.push(state(50.0, [0.5, 4.9, 0.0], v));
        let pose = car.pose(60.0).unwrap();
        assert!(gap(pose.position, [0.6, 0.0, 0.0]) < 1e-5);
    }

    #[test]
    fn holds_after_the_cap() {
        let p = [5.0, 5.0, 0.0];
        let v = [30.0, 0.0, 10.0];
        let mut car = RemoteCar::new();
        car.push(state(1000.0, p, v));
        let at_cap = car.pose(1000.0 + EXTRAPOLATE_CAP_MS).unwrap();
        assert!(gap(at_cap.position, along(p, v, EXTRAPOLATE_CAP_MS)) < 1e-5);
        for now in [1301.0, 2000.0, 9000.0] {
            let pose = car.pose(now).unwrap();
            assert_eq!(pose.position, at_cap.position);
            assert_eq!(pose.velocity, [0.0; 3]);
            assert_eq!(pose.angular_velocity, [0.0; 3]);
        }
    }

    #[test]
    fn a_resume_after_a_hold_starts_from_rest() {
        let v = [30.0, 0.0, 0.0];
        let mut car = RemoteCar::new();
        car.push(state(0.0, [0.0; 3], v));
        let held = car.pose(2000.0).unwrap();
        assert!(gap(held.position, [9.0, 0.0, 0.0]) < 1e-5);
        // The next snapshot 2 m on: blended from the held pose, at rest.
        car.push(state(2050.0, [11.0, 0.0, 0.0], v));
        let first = car.pose(2100.0).unwrap();
        assert_eq!(first.position, held.position);
        assert_eq!(first.velocity, [0.0; 3]);
        let half = car.pose(2200.0).unwrap();
        assert_eq!(half.velocity, [15.0, 0.0, 0.0]);
        let done = car.pose(2300.0).unwrap();
        assert!(gap(done.position, [11.0 + 30.0 * 0.25, 0.0, 0.0]) < 1e-5);
    }

    #[test]
    fn braking_to_a_stop_never_reverses() {
        // From 10 m/s at 10 m/s/s, at rest at 5 m after 1 s; snapshots every
        // 50 ms arriving 100 ms late. The blend's own velocity runs the car
        // 8 mm past the spot and back under a millimetre a frame; without the
        // stop rules the braking carried on would reverse it 27 mm a frame.
        let truth = |t: f64| {
            let s = (t / 1000.0).min(1.0);
            (
                [(10.0 * s - 5.0 * s * s) as f32, 0.0, 0.0],
                [(10.0 - 10.0 * s) as f32, 0.0, 0.0],
            )
        };
        let mut car = RemoteCar::new();
        let (mut next, mut now) = (0.0, 100.0);
        let mut last_x = 0.0f32;
        while now < 3000.0 {
            while next + 100.0 <= now {
                let (p, v) = truth(next);
                car.push(state(next, p, v));
                next += 50.0;
            }
            let x = car.pose(now).unwrap().position[0];
            assert!(x >= last_x - 1e-3, "backwards at {now}: {last_x} to {x}");
            assert!(x <= 5.0 + 0.01, "past the stop at {now}: {x}");
            last_x = x;
            now += FRAME;
        }
        assert!((last_x - 5.0).abs() < 1e-3);
    }

    #[test]
    fn a_wall_stop_is_clamped() {
        // 40 m/s, then 5 m/s backwards 50 ms later, a bounce off a wall: 900
        // m/s/s by the difference, carried at ACCEL_MAX.
        let mut car = RemoteCar::new();
        car.push(state(0.0, [0.0; 3], [40.0, 0.0, 0.0]));
        car.pose(40.0);
        let p = [2.0, 0.0, 0.0];
        let v = [-5.0, 0.0, 0.0];
        car.push(state(50.0, p, v));
        car.pose(60.0); // Blends; snapped or not, by 260 it is on the path.
        let pose = car.pose(300.0).unwrap();
        let expected = path(p, v, [-ACCEL_MAX, 0.0, 0.0], 250.0);
        assert!(gap(pose.position, expected) < 1e-4);
    }

    #[test]
    fn stale_and_bad_states_refused() {
        let mut car = RemoteCar::new();
        assert!(car.push(state(100.0, [0.0; 3], [0.0; 3])));
        assert!(!car.push(state(100.0, [1.0; 3], [0.0; 3])));
        assert!(!car.push(state(50.0, [1.0; 3], [0.0; 3])));
        // Against a pending state too, before any pose.
        assert!(car.push(state(150.0, [0.0; 3], [0.0; 3])));
        assert!(!car.push(state(120.0, [1.0; 3], [0.0; 3])));
        car.pose(150.0);
        assert!(!car.push(state(140.0, [1.0; 3], [0.0; 3])));
        assert_eq!(car.newest_ms(), Some(150.0));
        // Not a number, or no rotation.
        assert!(!car.push(state(f64::NAN, [0.0; 3], [0.0; 3])));
        assert!(!car.push(state(200.0, [f32::NAN, 0.0, 0.0], [0.0; 3])));
        assert!(!car.push(state(200.0, [0.0; 3], [f32::INFINITY, 0.0, 0.0])));
        let mut s = state(200.0, [0.0; 3], [0.0; 3]);
        s.rotation = [0.0; 4];
        assert!(!car.push(s));
        assert_eq!(car.newest_ms(), Some(150.0));
    }

    #[test]
    fn link_by_the_newest_state() {
        let mut car = RemoteCar::new();
        assert_eq!(car.link(0.0), Link::Lost);
        car.push(state(1000.0, [0.0; 3], [0.0; 3]));
        // Counted from a pushed state even before it is drawn.
        assert_eq!(car.link(1000.0), Link::Live);
        assert_eq!(car.link(2000.0), Link::Live);
        assert_eq!(car.link(2000.5), Link::Lagging);
        assert_eq!(car.link(6000.0), Link::Lagging);
        assert_eq!(car.link(6000.5), Link::Lost);
        car.push(state(5900.0, [0.0; 3], [0.0; 3]));
        assert_eq!(car.link(6000.5), Link::Live);
    }

    #[test]
    fn rotation_stays_unit_length() {
        // Unnormalised snapshots spinning on every axis, with corrections
        // that disagree; every frame's rotation of unit length.
        let mut car = RemoteCar::new();
        let mut seed = 12345u64;
        let mut rnd = || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((seed >> 40) as f32 / (1u64 << 24) as f32) * 2.0 - 1.0
        };
        let mut now = 0.0;
        for k in 0..200 {
            let mut s = state(50.0 * k as f64, [0.0; 3], [0.0; 3]);
            s.rotation = [3.0 * rnd(), 3.0 * rnd(), 3.0 * rnd(), 3.0 * rnd() + 0.01];
            s.angular_velocity = [4.0 * rnd(), 4.0 * rnd(), 4.0 * rnd()];
            car.push(s);
            for _ in 0..3 {
                now += FRAME;
                let q = car.pose(now).unwrap().rotation;
                assert!((length(q) - 1.0).abs() < 1e-5, "{q:?}");
            }
        }
    }

    #[test]
    fn a_turn_at_constant_yaw_rate_tracks() {
        // A circle of 50 m at 25 m/s, 0.5 rad/s about z (1.3 g); snapshots
        // every 50 ms arriving 100 ms late, frames at 60 Hz for 12 s. The
        // heading is exact. The position starts up to 0.16 m wide while the
        // first snapshot has no acceleration, then holds under 0.05 m.
        let (r, w) = (50.0f64, 0.5f64);
        let truth = |t_ms: f64| {
            let a = w * t_ms / 1000.0;
            (
                [(r * a.cos()) as f32, (r * a.sin()) as f32, 0.0],
                [(-r * w * a.sin()) as f32, (r * w * a.cos()) as f32, 0.0],
                yaw(a + std::f64::consts::FRAC_PI_2),
            )
        };
        let mut car = RemoteCar::new();
        let (mut next, mut now) = (0.0, 100.0);
        let (mut start_pos, mut settled_pos, mut worst_rot) = (0.0f32, 0.0f32, 0.0f64);
        while now < 12_000.0 {
            while next + 100.0 <= now {
                let (p, v, q) = truth(next);
                car.push(State {
                    time_ms: next,
                    position: p,
                    rotation: q,
                    velocity: v,
                    angular_velocity: [0.0, 0.0, w as f32],
                });
                next += 50.0;
            }
            let pose = car.pose(now).unwrap();
            let (p, _, q) = truth(now);
            let off = gap(pose.position, p);
            if now < 1000.0 {
                start_pos = start_pos.max(off);
            } else {
                settled_pos = settled_pos.max(off);
            }
            worst_rot = worst_rot.max(angle(pose.rotation, q));
            now += FRAME;
        }
        assert!(start_pos < 0.2, "{start_pos} m off the circle at the start");
        assert!(settled_pos < 0.05, "{settled_pos} m off the circle");
        assert!(worst_rot < 1e-5, "{worst_rot} rad off the heading");
    }

    #[test]
    fn slerp_ends_and_short_way() {
        let a = [0.0, 0.0, 0.0, 1.0];
        let b = [0.0, 0.0, 1.0, 0.0];
        assert_eq!(slerp(a, b, 0.0), a);
        assert_eq!(slerp(a, b, 1.0), b);
        let mid = slerp(a, b, 0.5);
        let h = std::f64::consts::FRAC_1_SQRT_2;
        assert!((mid[2] - h).abs() < 1e-12 && (mid[3] - h).abs() < 1e-12);
        // The same rotation with its sign flipped is the short way: no turn.
        let flipped = [-0.0, -0.0, -0.0, -1.0];
        let q = slerp(a, flipped, 0.5);
        assert!((q[3].abs() - 1.0).abs() < 1e-12);
    }
}
