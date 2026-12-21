//! The race HUD's leaderboard, its gaps and the split notice (item 167;
//! research note N16, `tools/research-next/NEXT.md` "N16", `n16_gap_spec.json`,
//! `n16_hud_spec.json`; R3 and R5 in `tools/research-races/RACES.md`).
//!
//! **The route's times** (`0x5F6E70`, the race's `+0xC34`, 0x804 bytes): a
//! lap's progress cut into 256 bins, each with a rate (progress a second)
//! and the seconds before it, and the lap's period. The builder walks the
//! track's roads (`0x5E4080`) and takes each node's lane chord at its speed;
//! that walk is not read yet (CLAIMS.md, "N16's route walk"), so the port
//! builds the empty walk's table: every bin at the builder's own first rate,
//! 40 over the route's length, a lap at 40 m/s. **Ours until the walk lands.**
//!
//! **A gap** (`0x5F82D0`): two racers' progress through the table, in race
//! ticks (4000 a second), `b`'s less `a`'s, rounded half up; a finished
//! racer's own finish time instead. The board calls it other against local,
//! so a car ahead reads negative.
//!
//! **The race's clock** (`now - race+0x10`, `race+0x10` stamped at the go
//! by `0x5FC900`): every finish (`+0x198`), lap stamp (`+0x30`), gap and
//! projection counts from the go, the player's and the racers' on the one
//! clock (`test_track::Race::now`), each stamp rounded to 0.01 s
//! ([`hundredths`]).
//!
//! **The board** (`0x4F6130`, `0x4DA190`, `0x4C6F30`, `0x4AAED0`): four rows
//! of `LBData_n` and `LeaderText_n`; the leader first, then the ranks about
//! the local racer (`visible_ranks`); a phase of 10 s showing each gap (the
//! local racer's own name) and one of 2 s showing names, `%d :` the rank in
//! both. A drift's board (`0x4DA570`, `0x4C6EC0`) is the first four of the
//! sorted score list, points in one phase and names in the other. Each
//! row's text is printed, cut at its object's buffer ([`changes`]).
//!
//! **The split notice** (`0x4DA090`, `0x4AA740`): `SplitTimeText`, the gap to
//! the leader (to second place when leading) at an event, green at or under
//! zero and red over it, hidden 3 s after the last.

use crate::feng::{feng_hash, printed, Changes, Package};
use crate::language::Strings;

/// `0x784268`: a race tick's seconds, as the f32 the executable holds.
pub const TICK: f64 = 0.000_250_000_011_874_362_8;

/// The board's rows (`feature+0x170`).
pub const ROWS: usize = 4;

/// One road node's measure for the table (`0x5F6E70`'s loop body): the
/// lane's two ends' progress, its XY chord, its arc along the route, the
/// node's speed byte and the roads the two ends project onto.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metric {
    pub progress_a: f32,
    pub progress_b: f32,
    pub chord_xy: f32,
    pub arc_delta: f32,
    pub speed: u8,
    pub road_a: i32,
    pub road_b: i32,
}

/// What the builder makes of a [`Metric`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Measured {
    pub adjusted_a: f32,
    pub adjusted_b: f32,
    pub bin: usize,
    pub retained_rate: f64,
    pub stored_rate: f32,
    pub ratio: f64,
    pub accepted: bool,
}

/// The bin of progress `x`: its fraction of a lap in 256ths.
fn bin_of(x: f32) -> usize {
    let x = x.max(0.0);
    ((f64::from(x) - f64::from(x).trunc()) * 256.0) as usize
}

/// A node's measure: the ends wrapped to within half a lap, the rate
/// `(b - a) / (chord / speed)`, refused unless both ends are on one road and
/// the arc is a quarter to four times the chord. `None` where the native
/// divides by a zero chord.
pub fn measure(m: &Metric) -> Option<Measured> {
    let (mut a, mut b) = (m.progress_a, m.progress_b);
    if f64::from(b) - f64::from(a) > 0.5 {
        a = (f64::from(a) + 1.0) as f32;
    } else if f64::from(a) - f64::from(b) > 0.5 {
        b = (f64::from(b) + 1.0) as f32;
    }
    if m.chord_xy == 0.0 {
        return None;
    }
    let chord = f64::from(m.chord_xy);
    let mut rate = if m.speed > 0 {
        (f64::from(b) - f64::from(a)) / (chord / f64::from(m.speed))
    } else {
        0.0
    };
    let ratio = f64::from(m.arc_delta).abs() / chord;
    if m.road_a != m.road_b || !(0.25..=4.0).contains(&ratio) {
        rate = 0.0;
    }
    Some(Measured {
        adjusted_a: a,
        adjusted_b: b,
        bin: bin_of(a),
        retained_rate: rate,
        stored_rate: rate as f32,
        ratio,
        accepted: rate > 0.0,
    })
}

/// The race's route-time table (`+0xC34`).
#[derive(Clone, Debug, PartialEq)]
pub struct RouteTimes {
    /// A lap's seconds (`+0`).
    pub period: f32,
    /// Progress a second in each bin (`+4 + 8i`).
    pub rates: [f32; 256],
    /// Seconds before each bin (`+8 + 8i`).
    pub prefix: [f32; 256],
}

impl RouteTimes {
    /// `0x5F6E70` over the walk's nodes, `scale` the route's length: each
    /// bin's first accepted rate, an empty bin the one before it (the first
    /// `40 / scale`), and the seconds summed bin by bin. `None` where the
    /// native would divide by a zero rate.
    pub fn build(scale: f32, nodes: &[Metric]) -> Option<RouteTimes> {
        let mut rates = [0.0f32; 256];
        for node in nodes {
            if let Some(m) = measure(node) {
                if m.accepted && rates[m.bin] == 0.0 {
                    rates[m.bin] = m.stored_rate;
                }
            }
        }
        let mut carry = 40.0 / f64::from(scale);
        let mut elapsed = 0.0f32;
        let mut prefix = [0.0f32; 256];
        for k in 0..256 {
            prefix[k] = elapsed;
            if rates[k] == 0.0 {
                rates[k] = carry as f32;
            }
            if rates[k] == 0.0 {
                return None;
            }
            elapsed = ((1.0 / 256.0) / f64::from(rates[k]) + f64::from(elapsed)) as f32;
            carry = f64::from(rates[k]);
        }
        Some(RouteTimes {
            period: elapsed,
            rates,
            prefix,
        })
    }

    /// `0x5EDD90`: the seconds to reach `progress` (laps and a fraction),
    /// under zero taken as zero.
    pub fn sample(&self, progress: f32) -> f32 {
        let x = f64::from(progress.max(0.0));
        let laps = x.trunc();
        let fraction = x - laps;
        let k = ((fraction * 256.0) as usize).min(255);
        let partial = (fraction - k as f64 / 256.0) / f64::from(self.rates[k]);
        (partial + laps * f64::from(self.period) + f64::from(self.prefix[k])) as f32
    }
}

/// A racer as the gap reads it (the race participant's fields).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Racer {
    /// Laps and the fraction (`+0x20`).
    pub progress: f32,
    /// Finished (`+0x10` is 1).
    pub finished: bool,
    /// The finish's race tick (`+0x198`).
    pub finish: u32,
    /// The lap (`+9`, signed).
    pub lap: i8,
    /// A kind 7 race's distance (`+0x24`).
    pub distance: f32,
}

/// `0x5F82D0(a, b)`: `b`'s time along the route less `a`'s, in ticks. Both
/// finished: their finish ticks' difference. One finished: its lap count's
/// time, then its finish against the clock `now` and the race's start. A
/// kind 7 race: their distances, a tick a 4000th.
pub fn gap(table: &RouteTimes, a: &Racer, b: &Racer, now: u32, start: u32, kind7: bool) -> i32 {
    if kind7 {
        return ((f64::from(a.distance) - f64::from(b.distance)) * 4000.0 + 0.5) as i64 as i32;
    }
    if a.finished && b.finished {
        return b.finish.wrapping_sub(a.finish) as i32;
    }
    let at = table.sample(if a.finished {
        f32::from(a.lap)
    } else {
        a.progress
    });
    let bt = table.sample(if b.finished {
        f32::from(b.lap)
    } else {
        b.progress
    });
    let mut q = ((f64::from(bt) - f64::from(at)) * 4000.0 + 0.5) as i64;
    if b.finished {
        q = q - i64::from(b.finish) - i64::from(start) + i64::from(now);
    } else if a.finished {
        q = q + i64::from(a.finish) + i64::from(start) - i64::from(now);
    }
    q as i32
}

/// `0x5F7EC0`'s other branch, a racer still running timed by its own pace:
/// with no leader to measure from (the standings' first, `race+0xBD0`, this
/// racer, not finished, or itself so timed, `+0x19C`), the race's ticks so
/// far over its share of the race, `progress / laps` (`+0x14` over the
/// race's laps, at least `0.01`, `0x78425C`), `trunc(elapsed k TICK 4000 +
/// 0.5)` with `k` the share's reciprocal as an f32, rounded to 0.01 s.
pub fn paced_finish(progress: f32, laps: i8, elapsed: u32) -> u32 {
    let per_lap = 1.0 / f64::from(f32::from(laps));
    let mut share = per_lap * f64::from(progress);
    if share < f64::from(0.01f32) {
        share = f64::from(0.01f32);
    }
    let k = (1.0 / share) as f32;
    let q = (f64::from(elapsed) * f64::from(k) * TICK * 4000.0 + 0.5) as i64;
    hundredths(q.clamp(0, i64::from(u32::MAX)) as u32)
}

/// Whether the close times its running racers from the leader
/// ([`projected_finish`]) or by their pace ([`paced_finish`]): the
/// standings' first finished (result 1) on its own time, not this racer
/// (`0x5F7F3A`..`0x5F7F58`).
pub fn leader_timed(leader_result: u8, leader_projected: bool) -> bool {
    leader_result == 1 && !leader_projected
}

/// `0x5F7EC0` as the race's close calls it (`0x60AAA0` and the post-race
/// menu's `0x53C8C0`, through `0x608CA0` and `0x606CB0`): a racer still
/// running is finished at the race's ticks so far less the table's seconds
/// from the leader's laps back to its progress, `elapsed - trunc((t(progress)
/// - t(laps)) 4000 + 0.5)` (`0x784264`, `0x784260`), the leader finished,
/// and rounded to 0.01 s as every finish is (`0x5F7FE7`, [`hundredths`]).
/// `elapsed` is the race's clock at the close (`test_track::Race::now`),
/// not rounded (`0x5F7EE3`: `now - race+0x10`).
pub fn projected_finish(table: &RouteTimes, progress: f32, laps: i8, elapsed: u32) -> u32 {
    let behind = f64::from(table.sample(progress)) - f64::from(table.sample(f32::from(laps)));
    let q = (behind * 4000.0 + 0.5) as i64;
    hundredths((i64::from(elapsed) - q).clamp(0, i64::from(u32::MAX)) as u32)
}

/// The walk's stop test (`0x5F6E70`): no next node; past three quarters of
/// the route with the finish 0 to 200 m ahead; or past 10,000 steps.
pub fn walk_stop(
    old_counter: u32,
    next_present: bool,
    travelled: f32,
    scale: f32,
    finish_delta: f32,
) -> &'static str {
    if !next_present {
        "next_NULL"
    } else if f64::from(travelled) > f64::from(scale) * 0.75 && (0.0..200.0).contains(&finish_delta)
    {
        "finish_window"
    } else if old_counter > 10_000 {
        "iteration_cap"
    } else {
        "continue"
    }
}

/// `0x4AAED0`: the ranks the four rows show, from 1, the leader first and
/// then those about `local_rank` (R3, `r3_leaderboard.py`).
pub fn visible_ranks(local_rank: usize, count: usize) -> Vec<usize> {
    let (mut behind, local, mut ahead) = (
        local_rank as i64 - 2,
        local_rank as i64 - 1,
        local_rank as i64,
    );
    let mut remaining = ROWS as i64 - 1;
    let (mut before, mut after) = (Vec::new(), Vec::new());
    for _ in 0..count {
        if remaining < 1 {
            break;
        }
        if behind > 0 && remaining > 1 {
            before.push(behind);
            remaining -= 1;
            behind -= 1;
        }
        if ahead < count as i64 && remaining > 0 {
            after.push(ahead);
            remaining -= 1;
            ahead += 1;
        }
    }
    let mut indices = vec![0i64];
    indices.extend(before.into_iter().rev());
    if local != 0 {
        indices.push(local);
    }
    indices.extend(after);
    indices
        .into_iter()
        .take(ROWS)
        .map(|index| index as usize + 1)
        .collect()
}

/// The board's two phases (`feature+0x1C0`, stamp `+0x1BC`): 10 s of gaps
/// or points, then 2 s of names. The tick that switches still draws the
/// phase it leaves.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cadence {
    /// In the names' phase.
    pub names: bool,
    pub stamp: u32,
}

impl Cadence {
    pub fn new(now: u32) -> Cadence {
        Cadence {
            names: false,
            stamp: now,
        }
    }

    /// This tick's phase to draw, names or not; the next is set.
    pub fn tick(&mut self, now: u32) -> bool {
        let drawn = self.names;
        let elapsed = f64::from(now.wrapping_sub(self.stamp) as i32) * TICK;
        if elapsed > if self.names { 2.0 } else { 10.0 } {
            self.names = !self.names;
            self.stamp = now;
        }
        drawn
    }
}

/// `0x4AA9F0`'s result labels by the racer's result (`0x5EE250`): Knocked
/// Out, Blown Engine, Totaled, Timeup, Disconnected, else Finished.
pub fn result_key(result: u8) -> u32 {
    match result {
        3 => 0x5D82_DBA2,
        8 => 0x01E6_6364,
        9 => 0xB7B7_5185,
        11 => 0x1CE1_29E0,
        12 => 0xA7DB_717F,
        _ => FINISHED_KEY,
    }
}

/// `FINISHED`.
pub const FINISHED_KEY: u32 = 0xD429_3449;

/// One racer as the board lists it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub name: String,
    /// Other against local, ticks (an ordinary race).
    pub gap: i32,
    /// Its result, once it has one (an ordinary race).
    pub result: Option<u8>,
    /// A drift's score.
    pub score: f32,
    /// A drift row's local flag (`+0x14`; the actual AI's too, R5).
    pub live: bool,
}

/// What a row's data box says.
#[derive(Clone, Debug, PartialEq)]
pub enum Data {
    Text(String),
    /// A language key.
    Key(u32),
}

/// One drawn row.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// Which entry, by rank from 0.
    pub index: usize,
    pub rank_text: String,
    pub data: Data,
    /// `SetPlayerColor` rather than `Init` on the backing, and on the data
    /// too in an ordinary race.
    pub highlighted: bool,
}

/// `%$d` of a signed whole number: grouped by commas (`0x43E950`).
pub fn points_text(score: f32) -> String {
    let value = score as i32;
    let digits = crate::feng::money(value.unsigned_abs());
    if value < 0 {
        format!("-{digits}")
    } else {
        digits
    }
}

/// An ordinary race's rows (`0x4C6F30`, `0x4AA890`, `0x4AA9F0`): `entries`
/// by rank, the local racer at `local_rank` (from 1).
pub fn ordinary_rows(entries: &[Entry], local_rank: usize, names: bool) -> Vec<Row> {
    let shown = entries.len().min(ROWS);
    visible_ranks(local_rank, entries.len())
        .into_iter()
        .take(shown)
        .map(|rank| {
            let index = rank - 1;
            let entry = &entries[index];
            let local = rank == local_rank;
            let data = if names || local {
                Data::Text(entry.name.clone())
            } else if let Some(result) = entry.result {
                Data::Key(result_key(result))
            } else {
                Data::Text(crate::race_hud::time_text(i64::from(entry.gap), 10))
            };
            Row {
                index,
                rank_text: format!("{rank} :"),
                data,
                highlighted: local,
            }
        })
        .collect()
}

/// A drift's rows (`0x4C6EC0`, `0x4AAC50`, `0x4AADC0`): the first four of
/// the sorted score list.
pub fn drift_rows(entries: &[Entry], names: bool) -> Vec<Row> {
    entries
        .iter()
        .take(ROWS)
        .enumerate()
        .map(|(index, entry)| Row {
            index,
            rank_text: format!("{} :", index + 1),
            data: if names {
                Data::Text(entry.name.clone())
            } else {
                Data::Text(points_text(entry.score))
            },
            highlighted: entry.live,
        })
        .collect()
}

/// The rows into the package: each row's data and rank written and shown,
/// its colour script run, the unused rows' data and rank hidden (their
/// backings keep their own visibility). A drift colours the backing only.
///
/// A row's text is printed (`0x537BE0`, `%s` and `%d :`, in `0x4AA890`,
/// `0x4AA9F0` and `0x4AADC0`), so it is cut at its object's buffer
/// ([`printed`]): a name, the profile's or a racer's, keeps 14 characters
/// on Street X's and a drift's board (`HUD_Short_Track`'s and
/// `HUD_Drift`'s `LBData_n`, `Sb` 15) and 31 on free roam's
/// (`HUD_SingleRace`'s, 32). A result's word is set by its key
/// (`0x50C900`), uncut.
pub fn changes(rows: &[Row], drift: bool, package: &Package, strings: &Strings) -> Changes {
    let mut changes = Changes::default();
    let set_player = feng_hash("SetPlayerColor");
    let init = feng_hash("Init");
    let object = |name: &str| package.named(name).first().map(|&at| &package.objects[at]);
    for (i, row) in rows.iter().enumerate() {
        let n = i + 1;
        let script = if row.highlighted { set_player } else { init };
        changes.object(&format!("LBBacking_{n}")).script = Some((script, 0.0));
        let data_name = format!("LBData_{n}");
        // A result's word a label (`0x4AAB7E`): `None` where a file lacks
        // it, the package's own text left.
        let text = match &row.data {
            Data::Text(text) => Some(printed(object(&data_name), text)),
            Data::Key(key) => strings.get(*key).map(str::to_string),
        };
        let data = changes.object(&data_name);
        data.hidden = Some(false);
        if text.is_some() {
            data.text = text;
        }
        if !drift {
            data.script = Some((script, 0.0));
        }
        let rank_name = format!("LeaderText_{n}");
        let text = printed(object(&rank_name), &row.rank_text);
        let rank = changes.object(&rank_name);
        rank.hidden = Some(false);
        rank.text = Some(text);
    }
    for n in rows.len() + 1..=ROWS {
        changes.object(&format!("LBData_{n}")).hidden = Some(true);
        changes.object(&format!("LeaderText_{n}")).hidden = Some(true);
    }
    changes
}

/// The split notice's animations.
pub const ZOOM_IN_GREEN: &str = "ZoominGreen";
pub const ZOOM_IN_RED: &str = "ZoominRed";

/// `0x4DA090`'s notice (`HUD+0x48`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SplitNotice {
    pub shown: bool,
    pub stamp: u32,
    pub text: Option<String>,
    /// The animation started, and when.
    pub animation: Option<(&'static str, u32)>,
}

impl SplitNotice {
    /// One tick, profile 0 (`0x83AA78`'s byte; which a player has is not
    /// read, so 0, the gap): `event` the local racer's `+0x0D` or `+0x0E`,
    /// `gap` local against the leader (second place when leading). A
    /// nonzero gap writes the text, and the first starts the animation and
    /// the stamp; with no event the notice hides 3 s after its stamp.
    pub fn tick(&mut self, event: bool, gap: i32, now: u32) {
        self.tick_value(event, (gap != 0).then_some(gap), now);
    }

    /// One tick at Split Time's value (`hud_options::split_value`): a value
    /// at an event writes the text, and the first starts the animation and
    /// the stamp; with no event the notice hides 3 s after its stamp.
    pub fn tick_value(&mut self, event: bool, value: Option<i32>, now: u32) {
        if let (true, Some(gap)) = (event, value) {
            self.text = Some(crate::race_hud::time_text(i64::from(gap), 2));
            if !self.shown {
                let zoom = if f64::from(gap) * TICK <= 0.0 {
                    ZOOM_IN_GREEN
                } else {
                    ZOOM_IN_RED
                };
                self.animation = Some((zoom, now));
                self.shown = true;
                self.stamp = now;
            }
        } else if !event && (f64::from(now) - f64::from(self.stamp)) * TICK > 3.0 {
            self.shown = false;
            self.text = None;
            self.animation = None;
        }
    }

    /// `SplitTimeText` as it stands at `now`.
    pub fn changes(&self, now: u32) -> Changes {
        let mut changes = Changes::default();
        let text = changes.object("SplitTimeText");
        match (&self.text, self.shown) {
            (Some(value), true) => {
                text.hidden = Some(false);
                text.text = Some(value.clone());
                if let Some((zoom, at)) = self.animation {
                    let ms = (f64::from(now.wrapping_sub(at)) * TICK * 1000.0) as f32;
                    text.script = Some((feng_hash(zoom), ms));
                }
            }
            _ => text.hidden = Some(true),
        }
        changes
    }
}

/// R2's split boundaries (`0x5EE620`), percentages: with no
/// `SplitTimeBoundary` marker in this install, 33 and 66 on from the start,
/// over 100 less 100; on a sprint a third and two thirds of the way to the
/// finish (`0x7842A4`, `0x7A5ED0`).
pub fn split_points(start: f32, finish: f32, sprint: bool) -> [f32; 2] {
    if sprint {
        [0.33f32, 0.66f32].map(|share| start + (finish - start) * share)
    } else {
        [33.0f32, 66.0f32].map(|step| {
            let at = start + step;
            if at > 100.0 {
                at - 100.0
            } else {
                at
            }
        })
    }
}

/// A race's board, held through it: the route's table for its length, the
/// cadence, the notice and each racer's finish tick (`+0x198`).
#[derive(Clone, Debug, Default)]
pub struct Live {
    times: Option<(f32, RouteTimes)>,
    pub cadence: Option<Cadence>,
    pub notice: SplitNotice,
    finish: Vec<Option<u32>>,
    /// The player's laps made when the notice last looked, to see a lap
    /// made (`+0x0D`) for Split Time's lap modes.
    pub laps_seen: u8,
}

impl Live {
    /// The table for a route `scale` long, built once.
    pub fn times(&mut self, scale: f32) -> Option<&RouteTimes> {
        if self.times.as_ref().is_none_or(|(s, _)| *s != scale) {
            self.times = RouteTimes::build(scale, &[]).map(|table| (scale, table));
        }
        self.times.as_ref().map(|(_, table)| table)
    }

    /// Racer `racer` finished at tick `ticks` of the race clock.
    pub fn finished(&mut self, racer: usize, ticks: u32) {
        if self.finish.len() <= racer {
            self.finish.resize(racer + 1, None);
        }
        self.finish[racer].get_or_insert(ticks);
    }

    pub fn finish(&self, racer: usize) -> Option<u32> {
        self.finish.get(racer).copied().flatten()
    }
}

/// Seconds as race ticks, from 0.
pub fn race_ticks(seconds: f32) -> u32 {
    (f64::from(seconds.max(0.0)) * 4000.0) as u32
}

/// Race ticks as the port's seconds (ours: the original keeps ticks).
pub fn tick_seconds(ticks: u32) -> f32 {
    (f64::from(ticks) / 4000.0) as f32
}

/// `0x577400(step)` on a tick count, in place. `0x577360` takes the
/// count's seconds over `step` (`0x784268`), rounded half up: the whole
/// part `0x75BED4`'s truncation, one less where it passes the f32 kept,
/// one more at a remainder of 0.5 or over (`0x784260`, `0x784250`); then
/// back to ticks (`0x784264`) and up to the next whole one, and seconds
/// again; `0x577400` takes those to ticks, `trunc(s 4000 + 0.5)`.
///
/// Every operation rounds to binary32, as the x87 does under the 24-bit
/// precision control Direct3D 9 sets (`tools/research-run95/GROUND.md`
/// section 12, the project's model; `car_vinyls` keeps the same): IEEE
/// f32 in the instructions' order, no fused multiply-adds. So the result
/// is not always whole hundredths: 64,760 ticks (16.19 s) come back as
/// 64,761, where the f32 product `1619 x 0.01 x 4000` passes 64,760. The
/// load (`fild`) is exact: the count's product with the tick is taken in
/// f64, exact under 2^29 ticks, and rounded once.
pub fn round_ticks(ticks: i32, step: f32) -> i32 {
    let tick = TICK as f32;
    let s = (f64::from(ticks) * f64::from(tick)) as f32 / step;
    let mut whole = s.trunc();
    if whole > s {
        whole -= 1.0;
    }
    let rounded = if s - whole < 0.5 { whole } else { whole + 1.0 };
    let t = rounded * step * 4000.0;
    let mut back = t.trunc();
    if back < t {
        back += 1.0;
    }
    let seconds = back * tick;
    (seconds * 4000.0 + 0.5).trunc() as i32
}

/// The race's stamps and finishes rounded to 0.01 s (`push 0x3C23D70A`
/// before `0x577400`): the go (`0x5FCA21`), each racer's go (`0x5FC9D3`),
/// each checkpoint's crossing (`0x5F7D38`), a finish taken at the clock
/// (`0x606D0A`), the race's own clock (`0x607730`) and a projection
/// (`0x5F7FE7`). Whole hundredths, a half up, through 40 minutes' ticks.
pub fn hundredths(ticks: u32) -> u32 {
    round_ticks(i32::try_from(ticks).unwrap_or(i32::MAX), 0.01).max(0) as u32
}

/// R5's sort of a drift's score list (`0x43E650`, then `0x43BF40`'s
/// bottom-up merges taking the right on a tie), highest first.
pub fn sort_scores(entries: &mut Vec<Entry>) {
    let mut out = std::mem::take(entries);
    let mut i = 0;
    let mut changed = false;
    while i + 1 < out.len() {
        if out[i].score > out[i + 1].score {
            i += 1;
        } else {
            let moved = out.remove(i + 1);
            out.insert(i, moved);
            i += 1;
            changed = true;
        }
    }
    if changed {
        let mut width = 1;
        while width < out.len() {
            let mut result = Vec::with_capacity(out.len());
            let mut start = 0;
            while start < out.len() {
                let left = &out[start..(start + width).min(out.len())];
                let right =
                    &out[(start + width).min(out.len())..(start + 2 * width).min(out.len())];
                let (mut a, mut b) = (0, 0);
                while a < left.len() || b < right.len() {
                    if b == right.len() || (a < left.len() && left[a].score > right[b].score) {
                        result.push(left[a].clone());
                        a += 1;
                    } else {
                        result.push(right[b].clone());
                        b += 1;
                    }
                }
                start += 2 * width;
            }
            out = result;
            width *= 2;
        }
    }
    *entries = out;
}

/// A downhill drift's three targets (`0x7FA5C0`, 52 bytes a track 4174 to
/// 4179: the track, then four classes of three difficulties), from the
/// executable (R5, `r5_drift_leaderboard_vectors.json`).
pub const DRIFT_TARGETS: [(u32, [[f32; 3]; 4]); 6] = [
    (
        4174,
        [
            [40000.0, 60000.0, 80000.0],
            [34000.0, 50000.0, 66000.0],
            [27000.0, 40000.0, 53000.0],
            [20000.0, 30000.0, 40000.0],
        ],
    ),
    (
        4175,
        [
            [60000.0, 150000.0, 250000.0],
            [53000.0, 130000.0, 220000.0],
            [46000.0, 110000.0, 185000.0],
            [40000.0, 90000.0, 150000.0],
        ],
    ),
    (
        4176,
        [
            [75000.0, 112000.0, 150000.0],
            [65000.0, 97000.0, 130000.0],
            [55000.0, 82000.0, 110000.0],
            [45000.0, 67000.0, 90000.0],
        ],
    ),
    (
        4177,
        [
            [100000.0, 150000.0, 200000.0],
            [86000.0, 130000.0, 170000.0],
            [73000.0, 110000.0, 145000.0],
            [60000.0, 90000.0, 120000.0],
        ],
    ),
    (
        4178,
        [
            [120000.0, 260000.0, 400000.0],
            [106000.0, 225000.0, 350000.0],
            [93000.0, 195000.0, 300000.0],
            [80000.0, 160000.0, 250000.0],
        ],
    ),
    (
        4179,
        [
            [100000.0, 200000.0, 300000.0],
            [91000.0, 175000.0, 260000.0],
            [83000.0, 150000.0, 220000.0],
            [75000.0, 125000.0, 180000.0],
        ],
    ),
];

/// The three targets' factors (`1`, `0x79DA48`, `0x79DA4C`).
pub const DRIFT_TARGET_FACTORS: [f32; 3] = [1.0, 0.949_999_988, 0.899_999_976];

/// `0x56D850`'s synthetic rows for a downhill drift: three targets below
/// the class and difficulty's score, `None` off tracks 4174 to 4179.
pub fn drift_targets(track: u32, class: usize, difficulty: usize) -> Option<[f32; 3]> {
    let (_, scores) = DRIFT_TARGETS.iter().find(|(id, _)| *id == track)?;
    let score = scores[class.min(3)][difficulty.min(2)];
    Some(DRIFT_TARGET_FACTORS.map(|factor| (f64::from(score) * f64::from(factor)) as f32))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `n16_gap_spec.json`: every node measure, table, sample, gap and walk
    /// stop.
    /// A racer half a lap short of a two-lap finish on a 1,000 m route at
    /// the empty walk's 40 m/s: 12.5 s more than the clock, in ticks.
    #[test]
    fn a_running_racer_is_timed_to_the_finish() {
        let table = RouteTimes::build(1000.0, &[]).unwrap();
        let elapsed = race_ticks(60.0);
        let at = projected_finish(&table, 1.5, 2, elapsed);
        assert!(
            (i64::from(at) - i64::from(race_ticks(72.5))).abs() <= 2,
            "{at}"
        );
        // At the finish already: the clock.
        assert_eq!(projected_finish(&table, 2.0, 2, elapsed), elapsed);
        // Rounded to 0.01 s as every finish (`0x5F7FE7`): 60.0105 s is
        // 60.01, and 60.015 s rounds up to 60.02.
        assert_eq!(projected_finish(&table, 2.0, 2, 240_042), 240_040);
        assert_eq!(projected_finish(&table, 2.0, 2, 240_060), 240_080);
    }

    /// With no leader finished on its own time (the player's blown engine,
    /// a knockout, a time up, or the leader itself still running), a
    /// running racer's finish is its pace's: 60 s for three quarters of the
    /// race is 80 s; under a hundredth of the race, a hundred times the
    /// clock.
    #[test]
    fn a_running_racer_without_a_finished_leader_is_timed_by_its_pace() {
        let elapsed = race_ticks(60.0);
        let at = paced_finish(1.5, 2, elapsed);
        assert!(
            (i64::from(at) - i64::from(race_ticks(80.0))).abs() <= 2,
            "{at}"
        );
        assert_eq!(at % 40, 0, "whole hundredths");
        // A sprint half run: twice the clock.
        let half = paced_finish(0.5, 1, elapsed);
        assert!(
            (i64::from(half) - i64::from(race_ticks(120.0))).abs() <= 2,
            "{half}"
        );
        // Barely moved: the share held at 0.01.
        let crawl = paced_finish(0.001, 1, race_ticks(1.0));
        assert!(
            (i64::from(crawl) - i64::from(race_ticks(100.0))).abs() <= 2,
            "{crawl}"
        );
        assert!(leader_timed(1, false));
        assert!(!leader_timed(1, true) && !leader_timed(8, false) && !leader_timed(0, false));
    }

    /// `0x577400` at 0.01, `0x577360`'s arithmetic ([`round_ticks`]) at
    /// binary32: whole hundredths, 40 ticks each, a half up, so 49.07 s
    /// stays 196,280 ticks; but where the f32 product of the hundredths
    /// passes the whole tick, one tick over (16.19 s is 64,761). The
    /// vectors are an exact binary32 emulation of `0x577360`-`0x577421`
    /// in the instructions' order (each op one rounding); through ten
    /// minutes 560 of every seventh tick differ from `(t + 20) / 40 x 40`,
    /// each by one tick. A tenth's step rounds to whole tenths, 196,280
    /// ticks to 196,401.
    #[test]
    fn the_stamps_round_to_hundredths() {
        for (ticks, rounded) in [
            (0, 0),
            (19, 0),
            (20, 40),
            (39, 40),
            (40, 40),
            (59, 40),
            (60, 80),
            (64_740, 64_761),
            (64_760, 64_761),
            (64_779, 64_761),
            (128_520, 128_521),
            (129_520, 129_521),
            (130_520, 130_521),
            (196_259, 196_240),
            (196_260, 196_280),
            (196_279, 196_280),
            (196_280, 196_280),
            (201_359, 201_360),
            (240_042, 240_040),
            (240_060, 240_080),
            (168_060, 168_080),
            (184_120, 184_120),
            (77_080, 77_080),
        ] {
            assert_eq!(hundredths(ticks), rounded, "{ticks}");
        }
        let (mut ticks, mut off) = (0u32, 0);
        while ticks < 10 * 60 * 4000 {
            let rounded = hundredths(ticks);
            let whole = (ticks + 20) / 40 * 40;
            assert!(rounded == whole || rounded == whole + 1, "{ticks}");
            off += usize::from(rounded != whole);
            ticks += 7;
        }
        assert_eq!(off, 560);
        // A tenth of a second: 400 ticks, 200 up.
        assert_eq!(round_ticks(199, 0.1), 0);
        assert_eq!(round_ticks(200, 0.1), 400);
        assert_eq!(round_ticks(196_280, 0.1), 196_401);
    }

    /// The split gap feeds the board's sign: a racer ahead reads negative.
    #[test]
    fn a_racer_ahead_reads_negative() {
        let table = RouteTimes::build(2560.0, &[]).unwrap();
        let ahead = Racer {
            progress: 0.75,
            lap: 1,
            ..Racer::default()
        };
        let local = Racer {
            progress: 0.5,
            lap: 1,
            ..Racer::default()
        };
        assert!(gap(&table, &ahead, &local, 0, 0, false) < 0);
        assert_eq!(visible_ranks(4, 6), vec![1, 3, 4, 5]);
        assert_eq!(visible_ranks(6, 6), vec![1, 4, 5, 6]);
        assert_eq!(visible_ranks(1, 6), vec![1, 2, 3, 4]);
    }
}
