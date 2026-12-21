//! The compiled cheat-code table and its controller (item 70, research note
//! N14 step 10, `n14_flow_spec.json`; `0x575770`, `0x576000`, `0x579D90`,
//! `0x579CB0`, `0x575FD0`, `0x57B8B0`, `0x579C90`, `0x579CA0`, `0x5760A0`,
//! `0x576090`).
//!
//! The controller (`865930`) owns 20 rows of 52 bytes (`7FB960`, built by
//! `0x575770`'s stores and the hash of each row's argument): the code
//! typed (`+0`, 32 bytes), the type `+20`, the argument `+24`, the exclusion
//! group `+28`, the duration `+2C`, the completion byte `+30`, the
//! preserve byte `+31` (kept over a game unload) and the enabled byte `+32`.
//! The 20 original rows are committed below as the constructor leaves them;
//! types 2 and 1 are the performance and visual unlocks (`need
//! performance`, `gimme visual`), 6 and 7 the sponsor and brand hashes and
//! 5 the cash codes.
//!
//! - **Typing** (`0x57B8B0`): while the controller is on, each character
//!   goes in a 32-byte ring (`+14`, indexed by the running count `+34`), and
//!   every row whose code is a case-insensitive suffix of what has been
//!   typed is activated. An accepted activation resets the count, so the
//!   rest of the table is tried with an empty history.
//! - **Activating** (`0x579CB0`): only an enabled row. It clears the
//!   completion byte of every row in its nonzero exclusion group, sets its
//!   own, and a type 5 row acts: argument 0 sets `8383C8`, 2 sets `86512C`
//!   to 200 and 4 `865130` to 1000, granting the cash (`0x500F80`) only if
//!   `86347C` and `500F90` are both zero; any other argument, 3 among the
//!   originals, does nothing. The controller then latches (`+5`), takes the
//!   duration (`+8`) and clears the count. A first completion also raises
//!   the notification (event 8).
//! - **The getters** (`0x576000`): the first row of a type and argument,
//!   its completion byte verbatim; none is 0. `0x579D90` is type 2.
//! - **Unloading** (`0x575FD0`, from `0x5815C0` when `89E7AC` and `89E7AD`
//!   are both zero): the rows with a clear preserve byte are cleared.
//! - **The constructor**: a type 7 row whose argument is the hash of the
//!   string at `79C1B8` is disabled when `864F24` is nonzero.
//!
//! The table is a compiled global, not part of the career's save.

/// The ring's size.
pub const RING: usize = 32;

/// One of the 20 original rows: code, type, argument.
pub const ORIGINAL: [(&str, u32, u32); 20] = [
    ("needperformance1", 2, 1),
    ("needperformance2", 2, 2),
    ("gimmevisual1", 1, 2),
    ("gimmevisual2", 1, 2),
    ("gimmechingy", 6, 1055379604),
    ("wannacapone", 6, 1047331016),
    ("wantmyd3", 6, 1424174377),
    ("shinestreetbright", 6, 3850068992),
    ("davidchoeart", 6, 2002830457),
    ("tunejapantuning", 6, 3119345),
    ("yodogg", 6, 7377057),
    ("opendoors", 6, 1269747321),
    ("needmybestbuy", 7, 2656234177),
    ("goforoldspice", 7, 1607973206),
    ("gottaedge", 7, 1153727384),
    ("gottahavebk", 7, 3479136371),
    ("gotmycingular", 7, 2085634872),
    ("regmybank", 5, 2),
    ("regmebaby", 5, 3),
    ("ordermebaby", 5, 4),
];

/// The argument the constructor's exception names (`79C1B8`'s string).
pub const EXCEPTION_ARGUMENT: u32 = 2656234177;

/// A row.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub index: usize,
    pub code: String,
    pub kind: u32,
    pub argument: u32,
    pub group: u32,
    pub duration: f32,
    pub complete: u8,
    pub preserve: u8,
    pub enabled: u8,
}

/// The rows as the constructor leaves them. `exception` is `864F24`.
pub fn rows(exception: bool) -> Vec<Row> {
    ORIGINAL
        .iter()
        .enumerate()
        .map(|(index, &(code, kind, argument))| Row {
            index,
            code: code.to_string(),
            kind,
            argument,
            group: 0,
            duration: 0.0,
            complete: 0,
            preserve: 1,
            enabled: u8::from(!(exception && kind == 7 && argument == EXCEPTION_ARGUMENT)),
        })
        .collect()
}

/// The controller's own fields (`+4` on, `+5` latch, `+8` time, `+14` ring,
/// `+34` count).
#[derive(Clone, Debug, PartialEq)]
pub struct Controller {
    pub enabled: u8,
    pub latch: u8,
    pub time: f32,
    pub ring: [u8; RING],
    pub count: u32,
}

impl Default for Controller {
    fn default() -> Self {
        Self {
            enabled: 1,
            latch: 0,
            time: 0.0,
            ring: [0; RING],
            count: 0,
        }
    }
}

/// The globals a cash code touches.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Side {
    pub g8383c8: u32,
    pub g86512c: u32,
    pub g865130: u32,
    pub g86347c: u32,
    pub g500f90: u32,
}

/// What an activation did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Activation {
    pub accepted: bool,
    /// The first completion: event 8.
    pub notify: bool,
    /// The rows whose completion an exclusion group cleared.
    pub cleared: Vec<usize>,
    /// The cash granted (`0x500F80`).
    pub grant: Option<u32>,
}

/// `0x576000`: the first row of a type and argument, its byte verbatim.
pub fn getter(rows: &[Row], kind: u32, argument: u32) -> u8 {
    rows.iter()
        .find(|r| r.kind == kind && r.argument == argument)
        .map_or(0, |r| r.complete)
}

/// `0x579D90`: the performance unlock of a level.
pub fn performance_level(rows: &[Row], level: u32) -> u8 {
    getter(rows, 2, level)
}

/// The completion of every row in a nonzero group is cleared.
pub fn clear_group(rows: &mut [Row], group: u32) -> Vec<usize> {
    if group == 0 {
        return Vec::new();
    }
    rows.iter_mut()
        .filter(|r| r.group == group)
        .map(|r| {
            r.complete = 0;
            r.index
        })
        .collect()
}

/// `0x579CB0`.
pub fn activate(rows: &mut [Row], index: usize, c: &mut Controller, side: &mut Side) -> Activation {
    if rows[index].enabled == 0 {
        return Activation {
            accepted: false,
            notify: false,
            cleared: Vec::new(),
            grant: None,
        };
    }
    let notify = rows[index].complete == 0;
    let cleared = clear_group(rows, rows[index].group);
    rows[index].complete = 1;
    let mut grant = None;
    if rows[index].kind == 5 {
        match rows[index].argument {
            0 => side.g8383c8 = 1,
            argument @ (2 | 4) => {
                let amount = if argument == 2 { 200 } else { 1000 };
                if argument == 2 {
                    side.g86512c = amount;
                } else {
                    side.g865130 = amount;
                }
                if side.g86347c == 0 && side.g500f90 == 0 {
                    side.g500f90 = amount;
                    grant = Some(amount);
                }
            }
            _ => {}
        }
    }
    c.latch = 1;
    c.time = rows[index].duration;
    c.count = 0;
    Activation {
        accepted: true,
        notify,
        cleared,
        grant,
    }
}

/// `0x57B8B0`: one typed character. Returns the activations, by row.
pub fn feed(
    rows: &mut [Row],
    c: &mut Controller,
    side: &mut Side,
    ch: u8,
) -> Vec<(usize, Activation)> {
    if c.enabled == 0 {
        return Vec::new();
    }
    c.ring[(c.count as usize) & (RING - 1)] = ch;
    c.count = c.count.wrapping_add(1);
    let mut matches = Vec::new();
    for index in 0..rows.len() {
        let code = rows[index].code.as_bytes().to_vec();
        let n = code.len();
        let count = c.count as usize;
        if count < n {
            continue;
        }
        let typed: Vec<u8> = (0..n)
            .map(|i| c.ring[(count - n + i) & (RING - 1)])
            .collect();
        if typed.eq_ignore_ascii_case(&code) {
            let activation = activate(rows, index, c, side);
            matches.push((index, activation));
        }
    }
    matches
}

/// `0x575FD0`: a game unload clears the rows with no preserve byte.
pub fn unload(rows: &mut [Row]) {
    for r in rows {
        if r.preserve == 0 {
            r.complete = 0;
        }
    }
}

/// `0x576090`: the bank a career reset sums, wrapping.
pub fn reset_bank(side: &Side) -> u32 {
    side.g86512c.wrapping_add(side.g865130)
}
