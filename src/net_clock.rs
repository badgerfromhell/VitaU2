//! The host's clock on a client: CLOCKSYNC samples to an offset (item 203).
//!
//! The rules are `tools/research-net/REPORT.md`, Q4 "Clock and start". A
//! client sends CLOCKSYNC holding its local send time; the host answers with
//! its own time; the client notes the local receive time. One exchange gives
//!
//! - the round trip, `rtt = received - sent`;
//! - an offset, `host_ms + rtt / 2 - received`, so that `host = local +
//!   offset`. It assumes the two legs took equal time; the error of one
//!   sample is half the difference between its legs.
//!
//! The last [`KEEP`] samples are kept. A sample whose round trip is negative,
//! over [`RTT_MAX_MS`] or not a number is refused. The estimate is the median
//! offset of the (up to) [`BEST`] samples with the lowest round trip: a short
//! round trip bounds how unequal its legs can have been, and the median
//! throws out the odd one among those. The round trip reported is the median
//! of the same samples. A tie on the round trip keeps the newer sample, and
//! the window of 32 lets a clock that drifts be followed.
//!
//! The exchange runs every [`SYNC_LOADING_MS`] while loading and every
//! [`SYNC_RACE_MS`] in a race; the transport owns that timer. Std only, no
//! `crate::` imports, so the module tests on its own.
//!
//! [`Clock`] is stage 0's filter (ours). [`SyncClock`] is the original's
//! rule, which `net_session` keeps: each client CARSPAM answered by
//! CARSPAMCLOCKSYNC in a race, stage 0's CLOCKSYNC in the room, both its
//! samples.

/// The CLOCKSYNC cadence while loading, in milliseconds.
pub const SYNC_LOADING_MS: f64 = 1000.0;
/// The CLOCKSYNC cadence in a race, in milliseconds.
pub const SYNC_RACE_MS: f64 = 2000.0;
/// How many of the newest samples are kept.
pub const KEEP: usize = 32;
/// How many of the kept samples, the lowest round trips, make the estimate.
pub const BEST: usize = 8;
/// A round trip longer than this is refused, in milliseconds.
pub const RTT_MAX_MS: f64 = 2000.0;

#[derive(Clone, Copy, Debug, Default)]
struct Sample {
    offset: f64,
    rtt: f64,
    /// The order it was taken in, to keep the newer of two equal round trips.
    seq: u64,
}

/// The host's clock as seen from a client.
#[derive(Clone, Debug)]
pub struct Clock {
    ring: [Sample; KEEP],
    /// Where the next sample goes.
    next: usize,
    len: usize,
    seq: u64,
    offset: Option<f64>,
    rtt: Option<f64>,
}

impl Default for Clock {
    fn default() -> Self {
        Self::new()
    }
}

impl Clock {
    pub fn new() -> Self {
        Self {
            ring: [Sample::default(); KEEP],
            next: 0,
            len: 0,
            seq: 0,
            offset: None,
            rtt: None,
        }
    }

    /// Forgets every sample, for a new session.
    pub fn clear(&mut self) {
        *self = Self::new();
    }

    /// One exchange: local send time, the host's time in the reply, local
    /// receive time (ms). A round trip under 0 or over [`RTT_MAX_MS`], or a
    /// time that is not a number, is refused and changes nothing.
    pub fn sample(&mut self, sent_ms: f64, host_ms: f64, received_ms: f64) {
        if !(sent_ms.is_finite() && host_ms.is_finite() && received_ms.is_finite()) {
            return;
        }
        let rtt = received_ms - sent_ms;
        if !(0.0..=RTT_MAX_MS).contains(&rtt) {
            return;
        }
        let offset = host_ms + rtt * 0.5 - received_ms;
        self.ring[self.next] = Sample {
            offset,
            rtt,
            seq: self.seq,
        };
        self.seq += 1;
        self.next = (self.next + 1) % KEEP;
        self.len = (self.len + 1).min(KEEP);
        self.estimate();
    }

    /// Recomputes the offset and round trip from the kept samples.
    fn estimate(&mut self) {
        let mut kept = self.ring;
        let kept = &mut kept[..self.len];
        // Lowest round trip first; of two equal ones, the newer first.
        kept.sort_unstable_by(|a, b| a.rtt.total_cmp(&b.rtt).then(b.seq.cmp(&a.seq)));
        let best = &kept[..self.len.min(BEST)];
        let mut offsets = [0.0f64; BEST];
        let mut rtts = [0.0f64; BEST];
        for (i, s) in best.iter().enumerate() {
            offsets[i] = s.offset;
            rtts[i] = s.rtt;
        }
        self.offset = median(&mut offsets[..best.len()]);
        self.rtt = median(&mut rtts[..best.len()]);
    }

    /// `host = local + offset`, once there is at least one sample.
    pub fn offset_ms(&self) -> Option<f64> {
        self.offset
    }

    /// The median round trip of the samples the offset came from.
    pub fn rtt_ms(&self) -> Option<f64> {
        self.rtt
    }

    /// The host's time at the local time `local_ms`.
    pub fn host_ms(&self, local_ms: f64) -> Option<f64> {
        self.offset.map(|o| local_ms + o)
    }

    /// The local time at the host's time `host_ms`.
    pub fn local_ms(&self, host_ms: f64) -> Option<f64> {
        self.offset.map(|o| host_ms - o)
    }

    /// How many samples are kept, at most [`KEEP`].
    pub fn samples(&self) -> usize {
        self.len
    }
}

/// An error past this re-syncs at once (`0x784D28`, 0.25 s).
pub const RESYNC_JUMP_MS: f64 = 250.0;
/// An error of at least this...
pub const RESYNC_ERROR_MS: f64 = 1.0;
/// ...of one sign this many times running re-syncs (`0x5836E0`).
pub const RESYNC_RUN: u32 = 5;

/// The host's clock on a client as the original keeps it (`0x5891B0`): the
/// one-way time is half the round trip of an echo (`0x8669F0`); the error
/// is `host + one-way - local`, the local being this clock's estimate; an
/// error past [`RESYNC_JUMP_MS`] re-syncs at once, and one of at least
/// [`RESYNC_ERROR_MS`] of the same sign [`RESYNC_RUN`] times running
/// re-syncs. How the original moves its sim clock on a re-sync
/// (`0x869234`, `0x866758`'s users) is not read: here a re-sync sets the
/// estimate to the newest exchange's (I), and between re-syncs it stands
/// still, so the race clock never drifts by jitter.
#[derive(Clone, Debug, Default)]
pub struct SyncClock {
    offset: Option<f64>,
    one_way: Option<f64>,
    run_sign: i8,
    run: u32,
    /// The re-syncs so far, the first included.
    pub resyncs: u32,
}

impl SyncClock {
    pub fn new() -> Self {
        Self::default()
    }

    /// One exchange, as [`Clock::sample`]'s: the local send time echoed, the
    /// host's time, the local receive time (ms). A round trip under 0 or
    /// over [`RTT_MAX_MS`] is refused.
    pub fn sample(&mut self, sent_ms: f64, host_ms: f64, received_ms: f64) {
        if !(sent_ms.is_finite() && host_ms.is_finite() && received_ms.is_finite()) {
            return;
        }
        let rtt = received_ms - sent_ms;
        if !(0.0..=RTT_MAX_MS).contains(&rtt) {
            return;
        }
        let one_way = rtt * 0.5;
        self.one_way = Some(one_way);
        let measured = host_ms + one_way - received_ms;
        let Some(offset) = self.offset else {
            self.offset = Some(measured);
            self.resyncs += 1;
            return;
        };
        let error = measured - offset;
        if error.abs() > RESYNC_JUMP_MS {
            self.resync(measured);
            return;
        }
        if error.abs() < RESYNC_ERROR_MS {
            self.run = 0;
            return;
        }
        let sign = if error > 0.0 { 1 } else { -1 };
        if sign == self.run_sign {
            self.run += 1;
        } else {
            self.run_sign = sign;
            self.run = 1;
        }
        if self.run >= RESYNC_RUN {
            self.resync(measured);
        }
    }

    fn resync(&mut self, measured: f64) {
        self.offset = Some(measured);
        self.run = 0;
        self.run_sign = 0;
        self.resyncs += 1;
    }

    /// `host = local + offset`, once there is an exchange.
    pub fn offset_ms(&self) -> Option<f64> {
        self.offset
    }

    /// The newest one-way time, ms.
    pub fn one_way_ms(&self) -> Option<f64> {
        self.one_way
    }

    pub fn host_ms(&self, local_ms: f64) -> Option<f64> {
        self.offset.map(|o| local_ms + o)
    }

    pub fn local_ms(&self, host_ms: f64) -> Option<f64> {
        self.offset.map(|o| host_ms - o)
    }
}

/// The median of `values` (the mean of the middle two for an even count);
/// None when empty. Sorts `values` in place.
fn median(values: &mut [f64]) -> Option<f64> {
    let n = values.len();
    if n == 0 {
        return None;
    }
    values.sort_unstable_by(|a, b| a.total_cmp(b));
    Some(if n % 2 == 1 {
        values[n / 2]
    } else {
        0.5 * (values[n / 2 - 1] + values[n / 2])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A small deterministic generator, 0 to 1.
    struct Lcg(u64);
    impl Lcg {
        fn next(&mut self) -> f64 {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((self.0 >> 11) as f64) / ((1u64 << 53) as f64)
        }
    }

    /// One exchange with the host `offset` ahead, sent at local `sent`, the
    /// legs taking `up` and `down` ms.
    fn exchange(clock: &mut Clock, offset: f64, sent: f64, up: f64, down: f64) {
        let host = sent + up + offset;
        clock.sample(sent, host, sent + up + down);
    }

    #[test]
    fn nothing_before_the_first_sample() {
        let clock = Clock::new();
        assert_eq!(clock.samples(), 0);
        assert_eq!(clock.offset_ms(), None);
        assert_eq!(clock.rtt_ms(), None);
        assert_eq!(clock.host_ms(10.0), None);
        assert_eq!(clock.local_ms(10.0), None);
    }

    #[test]
    fn one_sample_by_the_formula() {
        let mut clock = Clock::new();
        // Sent at 1000, the host says 5050, received at 1100.
        clock.sample(1000.0, 5050.0, 1100.0);
        assert_eq!(clock.samples(), 1);
        assert_eq!(clock.rtt_ms(), Some(100.0));
        assert_eq!(clock.offset_ms(), Some(4000.0));
        assert_eq!(clock.host_ms(1100.0), Some(5100.0));
    }

    #[test]
    fn symmetric_delay_converges_exactly() {
        let mut clock = Clock::new();
        let offset = -123_456.75;
        let mut rng = Lcg(7);
        for i in 0..40 {
            let leg = 3.0 + 30.0 * rng.next();
            exchange(&mut clock, offset, 1000.0 * i as f64, leg, leg);
            assert!((clock.offset_ms().unwrap() - offset).abs() < 1e-9);
        }
        assert_eq!(clock.samples(), KEEP);
    }

    /// 32 exchanges with legs of 4 ms (up) and 2 ms (down) plus `jitter`'s
    /// draw each, and a fifth of them with 150 to 400 ms more on one leg: the
    /// estimate's error.
    fn jittered(seed: u64, jitter: fn(&mut Lcg) -> f64) -> (f64, f64) {
        let mut rng = Lcg(seed);
        let mut clock = Clock::new();
        let offset = 98_765.0;
        for i in 0..32 {
            let mut up = 4.0 + jitter(&mut rng);
            let mut down = 2.0 + jitter(&mut rng);
            if rng.next() < 0.2 {
                if rng.next() < 0.5 {
                    up += 150.0 + 250.0 * rng.next();
                } else {
                    down += 150.0 + 250.0 * rng.next();
                }
            }
            exchange(&mut clock, offset, 2000.0 * i as f64, up, down);
        }
        (clock.offset_ms().unwrap() - offset, clock.rtt_ms().unwrap())
    }

    #[test]
    fn asymmetric_jitter_within_tolerance() {
        // The unequal bases alone put every sample 1 ms off; a spiked sample
        // is up to 200 ms off. Over 49 seeds:
        for seed in 1..50u64 {
            // Wi-Fi's shape, a floor and a tail: 5 ms mean jitter a leg. One
            // sample can be many ms off; the estimate stays within 3 ms
            // (2.85 at worst).
            let (err, rtt) = jittered(seed, |r| -5.0 * (1.0 - r.next()).ln());
            assert!(err.abs() < 3.0, "tail, seed {seed}: {err} ms off");
            assert!((6.0..=20.0).contains(&rtt), "tail, seed {seed}: rtt {rtt}");
            // Flat 0 to 20 ms a leg, the harder case: a sample up to 11 ms
            // off; the estimate within 6 ms (5.54 at worst).
            let (err, rtt) = jittered(seed, |r| 20.0 * r.next());
            assert!(err.abs() < 6.0, "flat, seed {seed}: {err} ms off");
            assert!((6.0..=46.0).contains(&rtt), "flat, seed {seed}: rtt {rtt}");
        }
    }

    #[test]
    fn outliers_refused() {
        let mut clock = Clock::new();
        clock.sample(1000.0, 50.0, 999.0); // Received before it was sent.
        clock.sample(1000.0, 50.0, 3000.1); // Over 2 s.
        clock.sample(f64::NAN, 50.0, 1000.0);
        clock.sample(1000.0, f64::INFINITY, 1010.0);
        clock.sample(1000.0, 50.0, f64::NAN);
        assert_eq!(clock.samples(), 0);
        assert_eq!(clock.offset_ms(), None);
        // Both ends of the range are taken.
        clock.sample(1000.0, 50.0, 1000.0);
        clock.sample(1000.0, 50.0, 3000.0);
        assert_eq!(clock.samples(), 2);
    }

    #[test]
    fn host_and_local_round_trip() {
        let mut clock = Clock::new();
        exchange(&mut clock, 4_321_000.5, 10_000.0, 12.0, 12.0);
        for local in [0.0, 1.5, 10_000.0, 86_400_000.25] {
            let host = clock.host_ms(local).unwrap();
            assert!((host - local - 4_321_000.5).abs() < 1e-6);
            assert!((clock.local_ms(host).unwrap() - local).abs() < 1e-6);
        }
    }

    #[test]
    fn fewer_than_eight_samples() {
        let mut clock = Clock::new();
        // Three samples, offsets 10, 35 and 10: the median 10.
        clock.sample(0.0, 15.0, 10.0); // rtt 10, offset 15 + 5 - 10 = 10
        clock.sample(100.0, 145.0, 120.0); // rtt 20, offset 145 + 10 - 120 = 35
        clock.sample(200.0, 225.0, 230.0); // rtt 30, offset 225 + 15 - 230 = 10
        assert_eq!(clock.samples(), 3);
        assert_eq!(clock.offset_ms(), Some(10.0));
        assert_eq!(clock.rtt_ms(), Some(20.0));
        // A fourth makes an even count: the mean of the middle two.
        clock.sample(300.0, 335.0, 340.0); // rtt 40, offset 335 + 20 - 340 = 15
        assert_eq!(clock.offset_ms(), Some(12.5));
        assert_eq!(clock.rtt_ms(), Some(25.0));
    }

    #[test]
    fn only_the_eight_lowest_round_trips_count() {
        let mut clock = Clock::new();
        // Eight quick samples at offset 500, then twenty slow ones far off.
        for i in 0..8 {
            exchange(&mut clock, 500.0, i as f64 * 1000.0, 5.0, 5.0);
        }
        for i in 8..28 {
            exchange(&mut clock, 500.0, i as f64 * 1000.0, 300.0, 20.0);
        }
        assert_eq!(clock.offset_ms(), Some(500.0));
        assert_eq!(clock.rtt_ms(), Some(10.0));
    }

    #[test]
    fn the_window_keeps_the_last_32() {
        let mut clock = Clock::new();
        // Eight very quick samples at an old offset, then 32 slower ones at a
        // new one: the old ones fall out of the window however quick.
        for i in 0..8 {
            exchange(&mut clock, 100.0, i as f64 * 1000.0, 0.5, 0.5);
        }
        assert_eq!(clock.offset_ms(), Some(100.0));
        for i in 8..40 {
            exchange(&mut clock, 140.0, i as f64 * 1000.0, 10.0, 10.0);
        }
        assert_eq!(clock.samples(), KEEP);
        assert_eq!(clock.offset_ms(), Some(140.0));
        assert_eq!(clock.rtt_ms(), Some(20.0));
    }

    #[test]
    fn a_tie_keeps_the_newer_samples() {
        let mut clock = Clock::new();
        // Equal round trips throughout; the clock drifts by 1 ms a sample.
        // The estimate follows the newest eight, not the oldest.
        for i in 0..20 {
            exchange(&mut clock, i as f64, i as f64 * 1000.0, 8.0, 8.0);
        }
        // Offsets 12 to 19; the median 15.5.
        assert_eq!(clock.offset_ms(), Some(15.5));
    }

    /// The original's rule: the first exchange sets the clock; small
    /// errors of mixed sign leave it; five of one sign re-sync; one past
    /// 0.25 s re-syncs at once.
    #[test]
    fn the_sync_clock_follows_the_original_s_rule() {
        let mut clock = SyncClock::new();
        assert_eq!(clock.host_ms(0.0), None);
        // Host 1000 ms ahead, a 20 ms round trip.
        exchange_sync(&mut clock, 1000.0, 0.0, 10.0, 10.0);
        assert_eq!(clock.offset_ms(), Some(1000.0));
        assert_eq!(clock.one_way_ms(), Some(10.0));
        // Jitter of +-3 ms either way: no re-sync.
        for (i, skew) in [3.0, -3.0, 2.0, -2.0, 3.0, -1.5, 2.5, -2.5]
            .iter()
            .enumerate()
        {
            exchange_sync(
                &mut clock,
                1000.0,
                100.0 * (i + 1) as f64,
                10.0 + skew,
                10.0,
            );
        }
        assert_eq!(clock.offset_ms(), Some(1000.0));
        assert_eq!(clock.resyncs, 1);
        // Under 1 ms breaks a run: four +2, one +0.5, four +2: none.
        for (i, skew) in [4.0, 4.0, 4.0, 4.0, 1.0, 4.0, 4.0, 4.0, 4.0]
            .iter()
            .enumerate()
        {
            exchange_sync(
                &mut clock,
                1000.0,
                2000.0 + 100.0 * i as f64,
                10.0 + skew,
                10.0,
            );
        }
        assert_eq!(clock.resyncs, 1);
        exchange_sync(&mut clock, 1000.0, 4000.0, 10.0, 10.0);
        // The host's clock moves 3 ms on: the fifth +3 re-syncs.
        for i in 0..4 {
            exchange_sync(&mut clock, 1003.0, 5000.0 + 100.0 * i as f64, 10.0, 10.0);
            assert_eq!(clock.offset_ms(), Some(1000.0));
        }
        exchange_sync(&mut clock, 1003.0, 5400.0, 10.0, 10.0);
        assert_eq!(clock.offset_ms(), Some(1003.0));
        assert_eq!(clock.resyncs, 2);
        // 300 ms off: at once.
        exchange_sync(&mut clock, 703.0, 6000.0, 10.0, 10.0);
        assert_eq!(clock.offset_ms(), Some(703.0));
        assert_eq!(clock.resyncs, 3);
        // A round trip out of range changes nothing.
        clock.sample(7000.0, 0.0, 6999.0);
        clock.sample(7000.0, 0.0, 9001.0);
        assert_eq!((clock.offset_ms(), clock.resyncs), (Some(703.0), 3));
        assert_eq!(clock.local_ms(1703.0), Some(1000.0));
    }

    fn exchange_sync(clock: &mut SyncClock, offset: f64, sent: f64, up: f64, down: f64) {
        clock.sample(sent, sent + up + offset, sent + up + down);
    }

    #[test]
    fn clear_forgets() {
        let mut clock = Clock::new();
        exchange(&mut clock, 5.0, 0.0, 1.0, 1.0);
        clock.clear();
        assert_eq!(clock.samples(), 0);
        assert_eq!(clock.offset_ms(), None);
    }
}
