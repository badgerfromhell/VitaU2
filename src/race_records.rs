//! The race records: each track's best time, best lap and best score as the
//! original keeps them (item 70; `tools/research-records/RECORDS.md`).
//!
//! - **The table** (the profile's `+0xA0FC`, `0x844ADC`; the options block's
//!   `+0x30E` in the PC file): 320 entries (`0x140`) of `[i16 track][u8
//!   laps][u8 backward][i32 value]`, kept per track, direction and laps
//!   (`0x502A50`'s key), filled from the first free slot and never emptied
//!   but by a new profile (`0x515AA0`). After it the original keeps
//!   counters (races started, first places, by kind): written by
//!   `0x515990`, `0x541A50` and `0x503040` and read by no code (the
//!   table's address is formed only by the two readers, the clear, the
//!   save, the load and the close), so not kept here.
//! - **Written at every race's close** (`0x60AAA0` -> `0x551430` ->
//!   `0x515990` -> `0x502DF0`, [`Records::register`]): a career race, a
//!   Quick Race or a test run, won or not, the player's record. The kind
//!   comes from the track's flags ([`kind`]); a drift's (kind 2) value is
//!   its best lap's points (`+0x140`), let in when the race's style sum
//!   (`+0x104`) beats the value kept; any other's the record's `+0x10`, its
//!   best lap or, with no lap made, its finish, let in when shorter. A
//!   race quit from the pause menu never closes, so keeps nothing.
//! - **An outrun closes as a race** ([`Run::outrun`]): `0x607180` makes it
//!   race kind 7 on free roam's track (4000, forward, `0x5404A0`) with no
//!   laps, stamping its start; the player's result, won or lost
//!   (`0x6078F4`, `0x608A85`), stamps its finish; the controller closes
//!   (`0x60B3A0`, `0x60AAA0`) and registers before it goes back to free
//!   roam (`0x5F8490`). The PC's profiles keep such an entry (track 4000,
//!   no laps). A Free Run's outrun too: the records are the profile's.
//! - **The dyno's close registers nothing defined**: its Test Run's result
//!   (`0x608CA0`) takes its finish from the lap stamp the race's finish
//!   line indexes (`+0xBF7`), which `0x5EE620` never sets for kind 8, so
//!   the value is whatever the heap left (0, refused, or the PC's negative
//!   `-2784615` on track 4706). Not built.
//! - **Read by two screens**: the crib's World Map (`0x4B1360` for the
//!   panel `0x496D70`) and Quick Race's track screen (`0x4CE170`), each
//!   through [`Records::best_time`] (`0x502AA0`: the least of the track's
//!   and direction's entries, any laps) or [`Records::best_score`]
//!   (`0x502C50`: the most), else the track's own default in `GLOBALB.BUN`
//!   (0 for every track). No other code reads the table: not the post-race
//!   pages (the record's "written" flag `+0x220` is read by none), not the
//!   status screen, not the HUD's "Lap Record" split.
//!
//! Ours on the card: `records.txt` in the profile's folder (`profiles`),
//! beside its `career.txt` and `quickrace.txt`, as the PC keeps the table in
//! the profile beside the career; written at the close that changed it,
//! whatever the run (a Quick Race keeps nothing of the career, but the
//! records are the profile's). A PC profile's are read from its file
//! (`pc_profile`).

/// The table's entries (`0x502E3A`, `0x502A80`: `0x140`).
pub const ENTRIES: usize = 0x140;
/// The PC file's block: the table and its counters (`0x53460C`).
pub const PC_BLOCK_BYTES: usize = 0xA50;
/// The file beside the profile's career (ours).
pub const FILE: &str = "records.txt";
/// The file's version (ours).
pub const VERSION: u32 = 1;
/// The kind whose value is a score (`0x502DF0`'s first argument 2: a drift).
pub const SCORE: u8 = 2;
/// No time (`0x502AA0` with neither an entry nor the track).
pub const NO_TIME: i32 = i32::MAX;
/// Free roam's track (`0x5404A0` sets `0x89E7A0` to 4000, the direction
/// 0): an outrun's key.
pub const FREE_ROAM: i16 = 4000;

/// `0x784268`: a tick's seconds, `0x7D7D3C` the 0 it is tested against.
const TICK_SECONDS: f32 = 0.000_25;
/// `0x78435C`, `0x784264`, `0x784260`: a default's ms to ticks, rounded.
const MS_TO_SECONDS: f32 = 0.001;
const TICKS_PER_SECOND: f32 = 4000.0;
const HALF: f32 = 0.5;

/// One entry of the table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    /// `+0`: the track's id (`0x89E7A0`).
    pub track: i16,
    /// `+2`: the race's laps (`0x89E7BC`).
    pub laps: u8,
    /// `+3`: 1 raced backward (`0x89E7A4`).
    pub backward: u8,
    /// `+4`: race ticks (4000 a second), or a drift's points.
    pub value: i32,
}

/// The kind a track's flags (`+0x94`) give (`0x551470`..`0x5514A8`): bit 0
/// a circuit 3, bit 1 a drag 1, bit 2 a sprint 0, bit 3 a drift 2
/// ([`SCORE`]), first set bit first; none for the rest (Street X, the
/// speedways, free roam).
pub fn kind(flags: u32) -> Option<u8> {
    if flags & 1 != 0 {
        Some(3)
    } else if flags & 2 != 0 {
        Some(1)
    } else if flags & 4 != 0 {
        Some(0)
    } else if flags & 8 != 0 {
        Some(SCORE)
    } else {
        None
    }
}

/// `__ftol` (`0x75BED4`): toward zero.
fn ftol(value: f64) -> i32 {
    value as i32
}

/// The style banks' sum (`0x56C7D0`, its cached `+0x9C`): each node's bank
/// truncated and added up. A drift race's player has one node, the drift.
pub fn style_sum(banks: &[f32]) -> f32 {
    banks.iter().map(|&bank| ftol(f64::from(bank)) as f32).sum()
}

/// A track's default time as `0x502AA0` reads it: its ms (`+0x9C` or
/// `+0xA0`) in ticks, `ftol(ms x 0.001 x 4000 + 0.5)` on the FPU.
pub fn default_ticks(ms: f32) -> i32 {
    ftol(f64::from(ms) * f64::from(MS_TO_SECONDS) * f64::from(TICKS_PER_SECOND) + f64::from(HALF))
}

/// What a close registers: the key and the player's record's fields
/// (`0x515DB0`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Run {
    /// [`kind`] of the track's flags.
    pub kind: Option<u8>,
    pub track: i16,
    pub backward: u8,
    pub laps: u8,
    /// `+0x10`: the best lap, or with no lap made the finish, in ticks.
    pub time: i32,
    /// `+0x104`: the style banks' sum ([`style_sum`]), 0 with none.
    pub style: f32,
    /// `+0x140` before its `ftol`: the best lap's points (`0x5EE2D0`, the
    /// most of the lap scores from 0).
    pub lap_points: f32,
}

impl Run {
    /// The player's at a race's close (`0x515DB0`): `+0x10` the best of its
    /// laps made, with none its finish (`race_stats::Record::tallied`'s
    /// best lap); `+0x104` the drift's total (its one style node) summed as
    /// [`style_sum`] does, 0 with no drift scored; `+0x140` its best lap's
    /// points. The kind from the track's flags (`flags`, none with no such
    /// track).
    pub fn player(
        flags: Option<u32>,
        track: i16,
        backward: bool,
        laps: u8,
        tally: &crate::race_stats::Tally,
        finish: i64,
        drift: Option<f32>,
    ) -> Run {
        let best = crate::race_stats::Record::tallied(tally, 1, finish).best_lap;
        Run {
            kind: flags.and_then(kind),
            track,
            backward: u8::from(backward),
            laps,
            time: best.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
            style: drift.map_or(0.0, |total| style_sum(&[total])),
            lap_points: tally.best_lap_points(),
        }
    }

    /// The player's at an outrun's close: free roam's track, forward, no
    /// laps (`0x607180` sets the race's laps `0x89E7BC` to 0 and leaves
    /// the track), and the outrun's length in ticks, from its start
    /// (`0x607180`, the race's `+0x10`) to the player's result, won or
    /// lost (`+0x198`; no lap is made, `0x515DB0` takes the finish). The
    /// kind from track 4000's flags (`flags`: none, so the shorter kept).
    pub fn outrun(flags: Option<u32>, ticks: i32) -> Run {
        Run {
            kind: flags.and_then(kind),
            track: FREE_ROAM,
            backward: 0,
            laps: 0,
            time: ticks,
            style: 0.0,
            lap_points: 0.0,
        }
    }

    /// Its runlog words (ours).
    pub fn describe(&self) -> String {
        format!(
            "track {} {} laps {} kind {} time {} style {} lap points {}",
            self.track,
            if self.backward != 0 {
                "backward"
            } else {
                "forward"
            },
            self.laps,
            self.kind.map_or("none".to_string(), |k| k.to_string()),
            self.time,
            self.style,
            self.lap_points
        )
    }
}

/// The table.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Records {
    entries: Vec<Entry>,
}

impl Records {
    /// The entries in their slots' order.
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// `0x502A50`: the entry of a key.
    fn find(&self, track: i16, backward: u8, laps: u8) -> Option<usize> {
        self.entries
            .iter()
            .position(|e| e.track == track && e.backward == backward && e.laps == laps)
    }

    /// `0x502DF0`: the run kept when its key has no entry and a slot is
    /// free, or when it beats the entry there; whether it was written (the
    /// record's `+0x220`).
    pub fn register(&mut self, run: &Run) -> bool {
        let score = run.kind == Some(SCORE);
        let time_valid = run.time != 0 && run.time != NO_TIME;
        let at = match self.find(run.track, run.backward, run.laps) {
            Some(at) => {
                // `0x502DA0`: a score past the value as the FPU compares
                // them (`fild`, `fcomp`), a time shorter.
                let value = self.entries[at].value;
                let better = if score {
                    f64::from(value) < f64::from(run.style)
                } else {
                    time_valid && run.time < value
                };
                if !better {
                    return false;
                }
                at
            }
            None => {
                if self.entries.len() >= ENTRIES {
                    return false;
                }
                if score {
                    // `fcomp 0.0`, `test ah,5`, `jnp`: under 0 refused, a
                    // NaN let in.
                    if run.style < 0.0 {
                        return false;
                    }
                } else if !time_valid || f64::from(run.time) * f64::from(TICK_SECONDS) == 0.0 {
                    return false;
                }
                self.entries.push(Entry {
                    track: run.track,
                    laps: run.laps,
                    backward: run.backward,
                    value: 0,
                });
                self.entries.len() - 1
            }
        };
        if score {
            self.entries[at].value = ftol(f64::from(run.lap_points));
        } else if time_valid {
            self.entries[at].value = run.time;
        }
        true
    }

    /// `0x502AA0`: the track's best time in a direction, the least of its
    /// entries whatever their laps; with none the track's default
    /// (`default`, its `+0x9C` and `+0xA0` ms through [`default_ticks`]),
    /// or [`NO_TIME`] with no such track.
    pub fn best_time(&self, track: i16, backward: u8, default: Option<[i32; 2]>) -> i32 {
        let best = self
            .entries
            .iter()
            .filter(|e| e.track == track && e.backward == backward)
            .map(|e| e.value)
            .min();
        match (best, default) {
            (Some(best), _) => best,
            (None, Some(ticks)) => ticks[usize::from(backward != 0)],
            (None, None) => NO_TIME,
        }
    }

    /// `0x502C50`: the track's best score in a direction, the most of its
    /// entries over 0; none over 0, the track's default (`+0xA4`, `+0xA8`),
    /// or 0 with no such track.
    pub fn best_score(&self, track: i16, backward: u8, default: Option<[i32; 2]>) -> i32 {
        let best = self
            .entries
            .iter()
            .filter(|e| e.track == track && e.backward == backward)
            .fold(0, |most, e| if most < e.value { e.value } else { most });
        match default {
            Some(scores) if best == 0 => scores[usize::from(backward != 0)],
            _ => best,
        }
    }

    /// The PC profile's table (the options block's `+0x30E`): its slots in
    /// order, the empty ones (track 0) left out.
    pub fn from_pc(block: &[u8]) -> Records {
        let entries = block
            .chunks_exact(8)
            .take(ENTRIES)
            .filter_map(|e| {
                let track = i16::from_le_bytes([e[0], e[1]]);
                (track != 0).then(|| Entry {
                    track,
                    laps: e[2],
                    backward: e[3],
                    value: i32::from_le_bytes([e[4], e[5], e[6], e[7]]),
                })
            })
            .collect();
        Records { entries }
    }

    /// The file's text: a header, `version=`, then a `record=` line an
    /// entry, each after a comment `describe` gives (the track's name and
    /// the value read out).
    pub fn format(&self, describe: &dyn Fn(&Entry) -> Option<String>) -> String {
        let mut text = String::from(
            "# The race records: each track's best time, best lap or best score\n\
             # (see SAVE_MANUAL.txt). record=track,direction,laps,value; the value\n\
             # in race ticks (4000 a second), a drift's in points.\n",
        );
        text.push_str(&format!("version={VERSION}\n"));
        for entry in &self.entries {
            if let Some(comment) = describe(entry) {
                text.push_str(&format!("# {comment}\n"));
            }
            text.push_str(&format!(
                "record={},{},{},{}\n",
                entry.track,
                if entry.backward != 0 {
                    "backward"
                } else {
                    "forward"
                },
                entry.laps,
                entry.value
            ));
        }
        text
    }

    /// The file read: the table, and the lines it could not take (a line
    /// that does not read, a track 0, a second entry of one key, a 321st).
    pub fn parse(text: &str) -> (Records, Vec<String>) {
        let mut records = Records::default();
        let mut refused = Vec::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                refused.push(line.to_string());
                continue;
            };
            match key.trim() {
                "version" if value.trim().parse::<u32>().is_ok_and(|v| v <= VERSION) => {}
                "record" => match entry(value) {
                    Some(e)
                        if records.entries.len() < ENTRIES
                            && records.find(e.track, e.backward, e.laps).is_none() =>
                    {
                        records.entries.push(e)
                    }
                    _ => refused.push(line.to_string()),
                },
                _ => refused.push(line.to_string()),
            }
        }
        (records, refused)
    }
}

/// A `record=` line's value.
fn entry(value: &str) -> Option<Entry> {
    let mut fields = value.split(',').map(str::trim);
    let track = fields.next()?.parse::<i16>().ok().filter(|&t| t != 0)?;
    let backward = match fields.next()? {
        "forward" | "0" => 0,
        "backward" | "1" => 1,
        _ => return None,
    };
    let laps = fields.next()?.parse::<u8>().ok()?;
    let value = fields.next()?.parse::<i32>().ok()?;
    fields.next().is_none().then_some(Entry {
        track,
        laps,
        backward,
        value,
    })
}

/// What the records read of a track (`GLOBALB.BUN`'s `0x34201`, `0x128`
/// bytes, `0x5D3E40` finding the first of an id).
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    /// `+0x8A`.
    pub id: i16,
    /// `+0x00`, `(4001) CC Outer Loop #1`.
    pub name: String,
    /// `+0x94`: the quick modes' bits, [`kind`]'s.
    pub flags: u32,
    /// `+0x9C`, `+0xA0`: the default best times, ms, forward and backward.
    pub times: [f32; 2],
    /// `+0xA4`, `+0xA8`: the default best scores.
    pub scores: [i32; 2],
}

const TRACK_CHUNK: u32 = 0x0003_4201;
const TRACK_BYTES: usize = 0x128;

fn word(bytes: &[u8], at: usize) -> Option<[u8; 4]> {
    bytes.get(at..at + 4)?.try_into().ok()
}

/// Every track record, in order.
pub fn tracks(globalb: &[u8]) -> Vec<Track> {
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
                    let end = r[..0x40].iter().position(|&b| b == 0).unwrap_or(0x40);
                    Some(Track {
                        id: i16::from_le_bytes([r[0x8A], r[0x8B]]),
                        name: String::from_utf8_lossy(&r[..end]).into_owned(),
                        flags: word(r, 0x94).map(u32::from_le_bytes)?,
                        times: [f(0x9C)?, f(0xA0)?],
                        scores: [i(0xA4)?, i(0xA8)?],
                    })
                })
                .collect();
        }
        at = next;
    }
    Vec::new()
}

/// `0x5D3E40`: the first track of an id.
pub fn find(tracks: &[Track], id: i16) -> Option<&Track> {
    tracks.iter().find(|track| track.id == id)
}

/// The comment over an entry in the file: the track's name, the direction,
/// the laps and the value read out, a time as the HUD prints it.
pub fn describe(tracks: &[Track], entry: &Entry) -> Option<String> {
    let track = find(tracks, entry.track)?;
    let value = if kind(track.flags) == Some(SCORE) {
        format!("{} points", entry.value)
    } else {
        crate::race_hud::time_text(i64::from(entry.value), 0)
            .trim()
            .to_string()
    };
    Some(format!(
        "{}, {}, {} lap{}: {value}",
        track.name,
        if entry.backward != 0 {
            "backward"
        } else {
            "forward"
        },
        entry.laps,
        if entry.laps == 1 { "" } else { "s" }
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(kind: Option<u8>, track: i16, laps: u8, time: i32) -> Run {
        Run {
            kind,
            track,
            backward: 0,
            laps,
            time,
            style: 0.0,
            lap_points: 0.0,
        }
    }

    /// The flags' kinds as `0x551430` reads them, first bit first, on the
    /// shipped tracks' own values (`tracks.py`): circuits `0x71`, sprints
    /// `0x34`, drags `0x02`, drifts `0x08`, 4708's `0x808`, Street X's
    /// `0x800` and the speedways' `0x2010` none.
    #[test]
    fn the_kind_is_the_first_flag() {
        assert_eq!(kind(0x71), Some(3));
        assert_eq!(kind(0x34), Some(0));
        assert_eq!(kind(0x02), Some(1));
        assert_eq!(kind(0x08), Some(SCORE));
        assert_eq!(kind(0x808), Some(SCORE));
        assert_eq!(kind(0x800), None);
        assert_eq!(kind(0x2010), None);
        assert_eq!(kind(0x10), None);
    }

    /// A time is kept per key, replaced only by a shorter one; 0 and
    /// `0x7FFFFFFF` never kept (`0x502DF0`, `0x502DA0`).
    #[test]
    fn a_time_is_kept_until_beaten() {
        let mut records = Records::default();
        assert!(!records.register(&run(Some(3), 4001, 3, 0)));
        assert!(!records.register(&run(Some(3), 4001, 3, NO_TIME)));
        assert!(records.entries().is_empty());
        assert!(records.register(&run(Some(3), 4001, 3, 312_280)));
        assert!(!records.register(&run(Some(3), 4001, 3, 312_280)));
        assert!(!records.register(&run(Some(3), 4001, 3, 400_000)));
        assert!(records.register(&run(Some(3), 4001, 3, 300_000)));
        // Another lap count is another key.
        assert!(records.register(&run(Some(3), 4001, 2, 350_000)));
        assert_eq!(records.entries().len(), 2);
        assert_eq!(records.entries()[0].value, 300_000);
        // A kind with no flags keeps a time as well (Street X).
        assert!(records.register(&run(None, 4601, 4, 107_800)));
        // A negative time is kept as any other (the PC's dyno entry).
        assert!(records.register(&run(None, 4706, 0, -2_784_615)));
    }

    /// A drift's value is its best lap's points, let in when the style sum
    /// beats the value kept, strictly: a later race with a greater sum and
    /// a lesser best lap writes the lesser (canon, `0x502DA0` against
    /// `+0x104`, `0x502EC6` writing `+0x140`).
    #[test]
    fn a_drift_keeps_its_best_lap_when_its_sum_beats_the_value() {
        let mut records = Records::default();
        let drift = |style: f32, lap_points: f32| Run {
            style,
            lap_points,
            ..run(Some(SCORE), 4311, 3, 0)
        };
        assert!(!records.register(&drift(-1.0, 50.0)));
        assert!(records.register(&drift(30_000.0, 11_158.9)));
        assert_eq!(records.entries()[0].value, 11_158);
        assert!(!records.register(&drift(11_158.0, 20_000.0)));
        assert!(records.register(&drift(11_159.0, 9_000.0)));
        assert_eq!(records.entries()[0].value, 9_000);
        // A score of 0 makes an entry (0 is not under 0).
        assert!(records.register(&Run {
            track: 4708,
            ..drift(0.0, 0.0)
        }));
    }

    /// The player's run at a close: the best lap made, else the finish; a
    /// drift's sum its total truncated and its value its best lap's points.
    #[test]
    fn the_players_run_is_its_record() {
        let mut tally = crate::race_stats::Tally::default();
        let none = Run::player(Some(0x71), 4001, false, 3, &tally, 500_000, None);
        assert_eq!((none.kind, none.time, none.style), (Some(3), 500_000, 0.0));
        tally.laps = vec![110_000, 0, 104_500, 120_000];
        tally.lap_points[1] = 4_000.5;
        tally.lap_points[2] = 7_100.9;
        let run = Run::player(Some(0x08), 4311, true, 3, &tally, 500_000, Some(12_345.9));
        assert_eq!(
            (run.kind, run.backward, run.time, run.style, run.lap_points),
            (Some(SCORE), 1, 104_500, 12_345.0, 7_100.9)
        );
        assert_eq!(
            Run::player(None, 4000, false, 0, &tally, 1, None).kind,
            None
        );
    }

    /// An outrun's close: free roam's key, forward with no laps, its length
    /// kept when shorter, won or lost; the PC's slot 0 (27,400 ticks) is
    /// such an entry. Track 4000's flags (`0x10`) give no kind.
    #[test]
    fn an_outrun_keeps_its_shortest_length() {
        let run = Run::outrun(Some(0x10), 27_400);
        assert_eq!(
            run,
            Run {
                kind: None,
                track: 4000,
                backward: 0,
                laps: 0,
                time: 27_400,
                style: 0.0,
                lap_points: 0.0
            }
        );
        let mut records = Records::default();
        assert!(records.register(&run));
        assert_eq!(
            records.entries(),
            &[Entry {
                track: 4000,
                laps: 0,
                backward: 0,
                value: 27_400
            }]
        );
        assert!(!records.register(&Run::outrun(Some(0x10), 30_000)));
        assert!(records.register(&Run::outrun(Some(0x10), 20_000)));
        assert_eq!(records.entries()[0].value, 20_000);
        // A race on a track keeps its own key beside it.
        assert!(records.register(&run_on(4001)));
        assert_eq!(records.entries().len(), 2);
        if let Ok(globalb) = std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN") {
            let flags = find(&tracks(&globalb), FREE_ROAM).map(|t| t.flags);
            assert_eq!(flags, Some(0x10));
            assert_eq!(Run::outrun(flags, 1).kind, None);
        }
    }

    fn run_on(track: i16) -> Run {
        Run {
            kind: Some(3),
            track,
            backward: 0,
            laps: 3,
            time: 300_000,
            style: 0.0,
            lap_points: 0.0,
        }
    }

    /// The table holds 320 entries; a new key past them is not kept, an
    /// old one still is.
    #[test]
    fn the_table_holds_320() {
        let mut records = Records::default();
        for track in 1..=ENTRIES as i16 {
            assert!(records.register(&run(Some(0), track, 1, 1000)));
        }
        assert_eq!(records.entries().len(), ENTRIES);
        assert!(!records.register(&run(Some(0), 4101, 1, 5)));
        assert!(records.register(&run(Some(0), 7, 1, 5)));
        assert_eq!(records.entries()[6].value, 5);
    }

    /// `0x502AA0`: the least of a track's direction's entries, any laps;
    /// none, the track's default rounded to ticks; no track, `0x7FFFFFFF`.
    /// `0x502C50`: the most over 0, else the default.
    #[test]
    fn the_screens_read_the_best_of_any_laps() {
        let mut records = Records::default();
        records.register(&run(Some(3), 4001, 3, 312_280));
        records.register(&run(Some(3), 4001, 2, 300_000));
        records.register(&Run {
            backward: 1,
            ..run(Some(3), 4001, 3, 250_000)
        });
        assert_eq!(records.best_time(4001, 0, Some([0, 0])), 300_000);
        assert_eq!(records.best_time(4001, 1, Some([0, 0])), 250_000);
        assert_eq!(records.best_time(4002, 0, Some([0, 0])), 0);
        let defaults = [1234.4f32, 75_500.0].map(default_ticks);
        assert_eq!(defaults, [4938, 302_000]);
        assert_eq!(records.best_time(4002, 1, Some(defaults)), 302_000);
        assert_eq!(default_ticks(0.0), 0);
        assert_eq!(records.best_time(9999, 0, None), NO_TIME);
        let drift = |track, lap_points| Run {
            style: 1e9,
            lap_points,
            ..run(Some(SCORE), track, 3, 0)
        };
        records.register(&drift(4311, 11_158.0));
        records.register(&Run {
            laps: 2,
            ..drift(4311, 27_437.0)
        });
        records.register(&drift(4312, 0.0));
        assert_eq!(records.best_score(4311, 0, Some([0, 0])), 27_437);
        assert_eq!(records.best_score(4312, 0, Some([7, 8])), 7);
        assert_eq!(records.best_score(4312, 1, Some([7, 8])), 8);
        assert_eq!(records.best_score(4313, 0, None), 0);
    }

    /// The file round-trips, and refuses what it cannot take.
    #[test]
    fn the_file_round_trips() {
        let mut records = Records::default();
        records.register(&run(Some(3), 4001, 3, 312_280));
        records.register(&Run {
            backward: 1,
            ..run(Some(1), 4402, 1, 161_080)
        });
        let text = records.format(&|e| Some(format!("track {}", e.track)));
        assert!(text.contains("# track 4001\nrecord=4001,forward,3,312280\n"));
        assert!(text.contains("record=4402,backward,1,161080\n"));
        let (back, refused) = Records::parse(&text);
        assert_eq!(back, records);
        assert!(refused.is_empty(), "{refused:?}");
        let (_, refused) = Records::parse(
            "version=1\nrecord=0,forward,1,5\nrecord=4001,up,1,5\nrecord=4001,1,3,9\n\
             record=4001,backward,3,10\nrecord=4001,forward,3\nbest=1\nversion=9\n",
        );
        assert_eq!(
            refused,
            [
                "record=0,forward,1,5",
                "record=4001,up,1,5",
                "record=4001,backward,3,10",
                "record=4001,forward,3",
                "best=1",
                "version=9"
            ]
        );
    }

    /// The shipped tracks' defaults are all 0, and every kind the career's
    /// events race reads one of the flags.
    #[test]
    fn the_shipped_defaults_are_zero() {
        let Ok(globalb) = std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN") else {
            return;
        };
        let all = tracks(&globalb);
        assert!(all.len() > 100);
        assert!(all
            .iter()
            .all(|t| t.times == [0.0, 0.0] && t.scores == [0, 0]));
        let first = find(&all, 4001).expect("4001");
        assert_eq!(kind(first.flags), Some(3));
        assert_eq!(
            describe(
                &all,
                &Entry {
                    track: 4001,
                    laps: 3,
                    backward: 0,
                    value: 312_280
                }
            )
            .as_deref(),
            Some("(4001) CC Outer Loop #1, forward, 3 laps: 1:18.07")
        );
    }
}
