//! A new career's reset, as the byte writes the original makes (item 70,
//! research note N14 step 11, `n14_reset_spec.json`; `0x531800`, `0x532830`,
//! `0x516480`, `0x503E70`, `0x5036F0`, `0x515800`, `0x515750`, `0x516500`).
//!
//! The reset is ordered: `0x5346F0` resets the receiver header, the two
//! profiles (`0x52A8A0`) and the two settings (`0x515AA0`) and last the
//! global career (`0x532830` with its flag), which resets the primary
//! garage again. It is not a blanket zeroing: each function writes named
//! fields and leaves the holes, which hold what the career had (the
//! objective manager's bytes `2..3`, `1B`, `29..2B` and `A7`; the generic
//! task `+C00..D1F`; the SMS manager's notification `+140C`; every unlisted
//! field of a garage slot or a profile).
//!
//! Here each function writes into an [`Image`]: a byte buffer that knows
//! which of its bytes were written, so a test can tell the writes from the
//! holes. The nested calls whose results are shared with other packets (the
//! stock and performance parts of a profile's presets, the temporary
//! `RideInfo`, the language and the audio classifier) are not replayed
//! here: a preset's rating (`0x5B6990`, `+0xC`) and its descriptor's
//! parts (`0x503950` from the shared stock and performance parts) are
//! symbolic in the packet and are left out of the image.
//!
//! Built: the objective manager, a descriptor's clear and encode, the garage
//! slots, the career's own fields, the profile's headers, special rows and
//! presets, the pointer index, the options, the settings (the player's name,
//! the language, the sound rows' classes) and `0x479220`'s masks.

use crate::career::{bstring_hash, career_container, chunk_in};

/// A buffer whose written bytes are known.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub data: Vec<u8>,
    written: Vec<bool>,
    /// The writes in order: offset and bytes.
    pub events: Vec<(usize, Vec<u8>)>,
}

impl Image {
    pub fn new(len: usize, seed: u8) -> Self {
        Self {
            data: vec![seed; len],
            written: vec![false; len],
            events: Vec::new(),
        }
    }

    /// Write `size` bytes of `value`, little-endian.
    pub fn put(&mut self, at: usize, size: usize, value: u64) {
        let bytes = value.to_le_bytes();
        self.put_bytes(at, &bytes[..size.min(8)]);
        if size > 8 {
            self.put_bytes(at + 8, &vec![0; size - 8]);
        }
    }

    pub fn put_bytes(&mut self, at: usize, bytes: &[u8]) {
        self.data[at..at + bytes.len()].copy_from_slice(bytes);
        self.written[at..at + bytes.len()].fill(true);
        self.events.push((at, bytes.to_vec()));
    }

    /// `count` words of `value`.
    pub fn words(&mut self, at: usize, count: usize, value: u32) {
        for i in 0..count {
            self.put(at + 4 * i, 4, u64::from(value));
        }
    }

    pub fn written_bytes(&self) -> usize {
        self.written.iter().filter(|&&w| w).count()
    }

    pub fn retained_bytes(&self) -> usize {
        self.data.len() - self.written_bytes()
    }
}

/// The manager's holes: `0x531800` leaves them alone.
pub const MANAGER_HOLES: [usize; 7] = [2, 3, 0x1B, 0x29, 0x2A, 0x2B, 0xA7];

/// `0x531800`: the objective manager's named fields at `base`.
pub fn manager(x: &mut Image, base: usize) {
    for o in [0, 1, 8, 9, 10, 12, 11, 0x27] {
        x.put(base + o, 1, 0);
    }
    for (o, n) in [
        (0xD, 4),
        (0x11, 4),
        (0x15, 2),
        (0x17, 1),
        (0x19, 1),
        (0x1A, 1),
        (0x1C, 4),
        (0x20, 4),
        (0x24, 1),
        (0x25, 1),
        (0x26, 1),
        (0x28, 1),
        (0x18, 1),
        (0xA4, 1),
    ] {
        x.put(base + o, n, 0);
    }
    x.words(base + 0x2C, 0x1E, 0);
    for (o, n) in [
        (0xA5, 1),
        (0xA6, 1),
        (0x108, 4),
        (0x110, 4),
        (0x118, 4),
        (0x10C, 4),
        (0x114, 4),
        (0x11C, 4),
        (4, 4),
    ] {
        x.put(base + o, n, 0);
    }
    for i in 0..8 {
        for j in 0..3 {
            x.put(base + 0xA8 + 12 * i + 4 * j, 4, 0);
        }
    }
    x.words(base + 0x120, 0x1C, 0);
}

/// `0x503E70`: a car descriptor's clear (`0x3C0` bytes at `b`, in its
/// native grouped order).
pub fn descriptor(x: &mut Image, b: usize) {
    for (o, count) in [
        (0x15C, 4),
        (0, 0x57),
        (0x16C, 0x40),
        (0x26C, 4),
        (0x27C, 4),
        (0x28C, 2),
        (0x294, 2),
        (0x2AC, 0x44),
        (0x29C, 4),
        (0x3BC, 1),
    ] {
        x.words(b + o, count, 0);
    }
}

/// `0x516480`: the five career garage slots at `b`.
pub fn garage(x: &mut Image, b: usize) {
    x.put(b + 0x812C, 4, 0);
    for i in 0..5usize {
        let o = b + 0x5958 + i * 0x7F8;
        descriptor(x, o + 0x430);
        for (d, n, v) in [
            (4, 4, u64::from(bstring_hash(&format!("CAREER_SLOT_{i}")))),
            (0, 4, 0),
            (8, 4, 0),
            (12, 4, 0),
            (16, 4, 4),
            (12, 4, 1),
            (0x7F0, 1, 1),
            (0x7F1, 1, 0),
        ] {
            x.put(o + d, n, v);
        }
        x.put(b + 0x812C, 4, (i + 1) as u64);
    }
}

/// The file offsets of the six stage rows (`0x34A18`, 80 bytes each), by
/// stage byte; a stage with none is 0. These stand for the pointers
/// `0x500700` stores at `+0x100`: relocatable original-file offsets, not
/// native memory.
pub fn stage_offsets(globalb: &[u8]) -> [u32; 8] {
    let mut out = [0u32; 8];
    let Some(container) = career_container(globalb) else {
        return out;
    };
    let Some((at, size)) = chunk_in(globalb, container, 0x0003_4A18) else {
        return out;
    };
    for row in 0..size / 0x50 {
        let offset = at + row * 0x50;
        if let Some(&stage) = globalb.get(offset) {
            if let Some(slot) = out.get_mut(usize::from(stage)) {
                if *slot == 0 {
                    *slot = offset as u32;
                }
            }
        }
    }
    out
}

/// `0x532830`: the global career's reset. `bank_a` and `bank_b` are
/// `86512C` and `865130` (`0x576090` sums them); `stages` are
/// [`stage_offsets`]. The calls that are other packets' (the garage again,
/// the clear of the first garage byte) are the caller's.
pub fn career(x: &mut Image, bank_a: u32, bank_b: u32, stages: &[u32; 8]) {
    x.put(0x7138, 1, 0);
    x.put(0x8764, 4, 0xBF80_0000);
    x.put(0x8704, 16, 0);
    x.put(0x7AFC, 4, 0);
    x.put(0x8868, 1, 0);
    x.put_bytes(0x7B00, &[0; 0xC00]);
    x.put(0x5D14, 4, 0x41F0_0000);
    for (o, n, v) in [
        (0x4210, 4, 0xFFFF_FFFFu64),
        (0x4214, 1, 0),
        (0x4215, 1, 0),
        (0x4216, 1, 0),
        (0x4218, 4, 0),
        (0x4220, 1, 0),
        (0x4224, 4, 0),
        (0x4228, 4, 0),
        (0x422C, 1, 0),
        (0x422D, 1, 0),
    ] {
        x.put(o, n, v);
    }
    x.words(0x5D20, 0x500, 0);
    for o in [0x7120, 0x7130, 0x7124, 0x7128] {
        x.put(o, 4, 0);
    }
    manager(x, 0x887C);
    x.put(0x7134, 4, u64::from(bank_a.wrapping_add(bank_b)));
    for o in [0x8744, 0x873C, 0x873D] {
        x.put(o, 1, 0);
    }
    x.put(0x8740, 4, u64::from(bstring_hash("CAREER_0")));
    for (i, &config) in stages.iter().enumerate() {
        let o = 0x72D8 + 0x104 * i;
        // `0x500700`: bytes 0 to FC cleared; FD to FF kept; the pointer.
        x.put_bytes(o, &[0; 0xFD]);
        x.put(o + 0x100, 4, u64::from(config));
    }
    x.put(0x7AF8, 4, 0);
    x.words(0x71C8, 0x40, 0);
    x.words(0x7148, 0x20, 0);
    x.words(0x72C8, 4, 0);
    x.put(0x872C, 4, 0);
    for o in [0x8869, 0x886D, 0x8871, 0x8875] {
        x.put(o, 4, 0x0101_0101);
    }
    x.put(0x8720, 4, 0);
    x.words(0x8768, 0x40, 0);
    for (o, n) in [
        (0x873E, 1),
        (0x873F, 1),
        (0x8879, 1),
        (0x713C, 4),
        (0x7144, 1),
        (0x7145, 1),
    ] {
        x.put(o, n, 0);
    }
}

/// `0x5036F0`: the pointer index at `base` (the profile's address): five
/// tables of pointers to the header, custom-slot, garage, special and
/// preset records.
pub fn pointer_index(x: &mut Image, base: u32) {
    x.words(0x9BD8, 0x5B, 0);
    for (at, start, n, stride) in [
        (0x9BD8usize, 0u32, 48u32, 28u32),
        (0x9C98, 0x544, 20, 0x434),
        (0x9CE8, 0x5954, 5, 0x7F8),
        (0x9CFC, 0x9A84, 12, 28),
        (0x9D2C, 0x8130, 6, 0x438),
    ] {
        for i in 0..n {
            x.put(
                at + 4 * i as usize,
                4,
                u64::from(base.wrapping_add(start + i * stride)),
            );
        }
    }
}

/// `0x515800` with `0x515750`: a profile's options. `hashes` are the two
/// default models' stock hashes (`0x516500` is handed 21 and ignores it:
/// the hardcoded primary).
pub fn options(x: &mut Image, hashes: &[u32]) {
    x.put(0, 4, 0);
    for i in 0..13 {
        for (j, v) in [1u64, 3, 1, 1, 1, 1, 0].into_iter().enumerate() {
            x.put(0x10 + 20 * i + j, 1, v);
        }
    }
    for (o, n, v) in [
        (0x2E, 2, 1u64),
        (0x42, 2, 1),
        (0x75, 1, 1),
        (0x18, 2, 0xFB5),
        (0x56, 2, 3),
        (0x50, 1, 2),
        (0xCE, 2, 0),
        (0xC5, 1, 0),
        (0x76, 1, 0),
        (0xDA, 1, 0),
        (0xE0, 2, 0x11F9),
        (0xDC, 1, 0),
        (0xE2, 2, 10),
        (0x61, 1, 5),
        (0x108, 4, 2),
        (0x10C, 4, 0),
    ] {
        x.put(o, n, v);
    }
    for (i, &v) in hashes.iter().enumerate() {
        x.put(4 + 4 * i, 4, u64::from(v));
    }
    // `0x515750` at options + 0x100 overwrites the loop's defaults.
    for (o, n, v) in [
        (1, 1, 3u64),
        (5, 1, 3),
        (0, 1, 1),
        (2, 1, 1),
        (3, 1, 1),
        (4, 1, 1),
        (0x19, 1, 1),
        (0x1A, 1, 0),
        (0x14, 4, 0),
        (0x1C, 2, 0),
        (0x20, 4, 0),
        (0x1E, 2, 3),
    ] {
        x.put(0x100 + o, n, v);
    }
    for i in 0..7 {
        for (o, n, v) in [(0, 1, 0u64), (1, 1, 0), (4, 2, 0), (8, 4, 0), (6, 2, 3)] {
            x.put(0x124 + 12 * i + o, n, v);
        }
    }
    x.put(0x178, 1, 0);
    x.put(0x179, 1, 0);
}

/// `0x516500`'s test of a `CarTypeInfo` record for a profile's list: used
/// (`+40` nonzero), flags `+DA` bit 1, and class `+844` 0, or 2 with the
/// debug byte `838470` nonzero.
pub fn car_selected(byte40: u8, flags_da: u8, class_844: u32, debug: u32) -> bool {
    byte40 != 0 && flags_da & 2 != 0 && (class_844 == 0 || (class_844 == 2 && debug != 0))
}

/// `0x5329D0`: the first nonzero garage byte cleared. Returns its index.
pub fn clear_first_nonzero(bytes: &mut [u8]) -> Option<usize> {
    let at = bytes.iter().position(|&b| b != 0)?;
    bytes[at] = 0;
    Some(at)
}

/// The special places a profile lists (`0x7F7C6C`'s eight names): the
/// sponsors' and artists' slots, each `SPONSOR_<name>`.
pub const SPECIAL_NAMES: [&str; 8] = [
    "CHINGY",
    "CAPONE",
    "D3",
    "SHINESTREET",
    "DAVIDCHOE",
    "JAPANTUNING",
    "SNOOP_DOGG",
    "THE_DOORS",
];

/// The six online presets (`0x8641A8`, filled by the static initialiser
/// `0x77D3B0`): type, name, and the `CarTypeInfo` index of the model.
pub const ONLINE_PRESETS: [(u32, &str, u32); 6] = [
    (0, "ONLINE_CAREER_CIRCUIT", 4),
    (1, "ONLINE_CAREER_SPRINT", 1),
    (2, "ONLINE_CAREER_DRAG", 3),
    (3, "ONLINE_CAREER_DRIFT", 2),
    (4, "ONLINE_CAREER_URL", 0),
    (10, "ONLINE_CAREER_STREET_CROSS", 1),
];

/// A `CarTypeInfo` record as the profile's list reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProfileCar {
    pub model: u32,
    pub byte40: u8,
    pub flags_da: u8,
    pub class: u32,
    /// `bStringHash("STOCK_" + name)`.
    pub stock_hash: u32,
}

/// The records of `GLOBALB.BUN`'s car table (46 of them).
pub fn profile_cars(globalb: &[u8]) -> Vec<ProfileCar> {
    let Some(base) = crate::car_suspension::car_table_base(globalb) else {
        return Vec::new();
    };
    let stride = crate::car_suspension::RECORD_STRIDE;
    // The table's size comes from its chunk (`0x34600`, aligned to 16).
    let mut count = 0;
    let mut at = 0usize;
    while at + 8 <= globalb.len() {
        let word = |k: usize| u32::from_le_bytes(globalb[k..k + 4].try_into().unwrap());
        let (id, size) = (word(at), word(at + 4) as usize);
        if id == 0x0003_4600 {
            count = (at + 8 + size).saturating_sub(base) / stride;
            break;
        }
        match at.checked_add(8 + size) {
            Some(next) if next > at => at = next,
            _ => break,
        }
    }
    let mut out = Vec::new();
    for model in 0..count {
        let at = base + model * stride;
        let raw = &globalb[at..at + 32];
        let stop = raw.iter().position(|&b| b == 0).unwrap_or(32);
        let name = String::from_utf8_lossy(&raw[..stop]).into_owned();
        let class = u32::from_le_bytes(globalb[at + 0x844..at + 0x848].try_into().unwrap());
        out.push(ProfileCar {
            model: model as u32,
            byte40: globalb[at + 0x40],
            flags_da: globalb[at + 0xDA],
            class,
            stock_hash: bstring_hash(&format!("STOCK_{name}")),
        });
    }
    out
}

/// `0x516500` through `0x52A7F0` and `0x5036F0`: a profile's 48 headers,
/// its 20 custom slots, the career garage, the special rows, the online
/// presets and the pointer index. `debug` is `838470`, `base` the profile's
/// address. Returns the models chosen for the list. What the presets'
/// factory (`0x516B90`) computes from the shared stock and performance
/// parts (the rating at `+0xC`, the encoded descriptor at `+0x18`) is the
/// other packets' and is not written here.
pub fn profile_headers(
    x: &mut Image,
    cars: &[ProfileCar],
    debug: u32,
    base: u32,
) -> Vec<ProfileCar> {
    x.put(0x540, 4, 0);
    for i in 0..48 {
        for (d, v) in [(4, 0u64), (8, 0), (12, 0), (16, 0), (20, 1)] {
            x.put(i * 28 + d, 4, v);
        }
    }
    let mut chosen: Vec<ProfileCar> = Vec::new();
    for c in cars {
        if !car_selected(c.byte40, c.flags_da, c.class, debug) || chosen.len() >= 48 {
            continue;
        }
        let o = chosen.len() * 28;
        for (d, v) in [
            (8, u64::from(c.stock_hash)),
            (20, 1),
            (16, 1),
            (4, 0),
            (12, 0),
            (24, u64::from(c.model)),
        ] {
            x.put(o + d, 4, v);
        }
        chosen.push(*c);
        x.put(0x540, 4, chosen.len() as u64);
    }
    for i in 0..20 {
        for (d, v) in [(4, 0u64), (8, 0), (12, 0), (16, 0), (20, 2)] {
            x.put(0x544 + i * 0x434 + d, 4, v);
        }
    }
    garage(x, 0);
    x.put(0x9BD4, 4, 0);
    for i in 0..12 {
        for (d, v) in [(4, 0u64), (8, 0), (12, 0), (16, 0), (20, 8)] {
            x.put(0x9A84 + 28 * i + d, 4, v);
        }
    }
    for (i, name) in SPECIAL_NAMES.iter().enumerate() {
        let o = 0x9A84 + 28 * i;
        for (d, v) in [
            (8, u64::from(bstring_hash(&format!("SPONSOR_{name}")))),
            (4, 0),
            (12, 0),
            (16, 0),
            (20, 8),
            (24, u64::from(bstring_hash(name))),
            (16, 1),
        ] {
            x.put(o + d, 4, v);
        }
        x.put(0x9BD4, 4, (i + 1) as u64);
    }
    for (index, &(kind, name, model)) in ONLINE_PRESETS.iter().enumerate() {
        let o = 0x8130 + index * 0x438;
        x.put(o + 0x434, 4, u64::from(kind));
        // A preset whose model is not in the list dereferences null
        // natively; every original one resolves.
        if !chosen.iter().any(|c| c.model == model) {
            continue;
        }
        for (d, v) in [
            (8, u64::from(bstring_hash(name))),
            (4, 0u64),
            (12, 0),
            (20, 2),
            (16, 1),
        ] {
            x.put(o + d, 4, v);
        }
        for k in 0..5 {
            x.put_bytes(o + 0x360 + k * 0x29, &[100; 0x29]);
        }
        x.put(o + 20, 4, 16);
    }
    x.put(0x9A80, 4, 6);
    pointer_index(x, base);
    chosen
}

/// `0x503950`: a car descriptor (`0x348` bytes) encoded from its part hashes
/// (170, at `+C`) and its 94 performance bytes (at `+2B4`); the word at `+4`
/// is kept.
pub fn descriptor_encode(x: &mut Image, model_name: &str, parts: &[u32], performance: &[u8]) {
    x.put(8, 4, u64::from(bstring_hash(model_name)));
    for (i, &v) in parts.iter().enumerate() {
        x.put(12 + 4 * i, 4, u64::from(v));
    }
    x.put_bytes(0x2B4, performance);
    x.put(0, 4, 1);
}

/// The class `0x515AA0` gives a sound row: 1 for a front-end row; for any
/// other the comparison is against the FIRST row's name: in-game 2, all
/// 3, else 0.
pub fn audio_class(current: &str, first: &str) -> u8 {
    if current == "FE" {
        1
    } else if first == "IG" {
        2
    } else if first == "AL" {
        3
    } else {
        0
    }
}

/// The 27 sound rows' names (`0x7ECD8C`): six front-end rows, then
/// in-game.
pub fn audio_names() -> [&'static str; 27] {
    std::array::from_fn(|i| if i < 6 { "FE" } else { "IG" })
}

/// `0x479220`'s masks and counts over the rows (index, class): class 1 sets
/// the front end's bit, 2 the in-game one, 3 both; the shift is `index & 31`.
/// Returns the two masks and the two counts.
pub fn sound_binding(rows: &[(u32, u8)]) -> [u32; 4] {
    let (mut masks, mut counts) = ([0u32; 2], [0u32; 2]);
    for &(index, class) in rows {
        for (k, valid) in [class == 1 || class == 3, class == 2 || class == 3]
            .into_iter()
            .enumerate()
        {
            if valid {
                masks[k] |= 1 << (index & 31);
                counts[k] += 1;
            }
        }
    }
    [masks[0], masks[1], counts[0], counts[1]]
}

/// `0x516B90`'s search: the first profile row of the model.
pub fn default_selection(rows: &[(u32, u32)], model: u32) -> u32 {
    rows.iter()
        .find(|(m, _)| *m == model)
        .map_or(0, |(_, hash)| *hash)
}

/// What the settings reset found for the name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsName {
    pub key: u32,
    /// `None` when neither the key nor the fallback translates: the copy
    /// dereferences null natively.
    pub name: Option<String>,
}

/// `0x515AA0`: a profile's settings. `player` 0 is `No Profile`, any other
/// `Player 2`; `language` answers a hash; `hashes` are the options' default
/// models.
pub fn settings(
    x: &mut Image,
    player: u32,
    language_id: u32,
    hashes: &[u32],
    language: &dyn Fn(u32) -> Option<String>,
) -> SettingsName {
    x.words(0, 8, 0);
    let key = if player == 0 {
        0xCF4F_80C2
    } else {
        0xD871_33BD
    };
    let text = language(key).or_else(|| language(crate::sms_data::DEFAULT_STRING));
    x.words(0, 8, 0);
    let Some(text) = text else {
        return SettingsName { key, name: None };
    };
    let mut bytes: Vec<u8> = text.chars().map(|c| c as u32 as u8).collect();
    bytes.push(0);
    x.put_bytes(0, &bytes);
    for (o, v) in [(0x20, 0u64), (0xA0F9, 0), (0xA0F8, 1), (0xA0FA, 1)] {
        x.put(o, 1, v);
    }
    // `0x515800` on the options at `+D4`.
    let mut child = Image::new(0x180, 0);
    options(&mut child, hashes);
    for (at, bytes) in &child.events {
        x.put_bytes(0xD4 + at, bytes);
    }
    x.put(0x250, 4, 1);
    x.put(0x70, 4, u64::from(language_id));
    x.put(0x254, 4, 0);
    x.words(0x258, 0x20, 0);
    let names = audio_names();
    for (index, name) in names.iter().enumerate() {
        let o = 0x2D8 + 8 * index;
        x.put(o, 4, 0);
        x.put(o + 4, 1, u64::from(audio_class(name, names[0])));
    }
    x.words(0xA0FC, 0x294, 0);
    x.put(0xA0F4, 4, 0);
    SettingsName {
        key,
        name: Some(text),
    }
}

/// `0x531800` on the objective manager: its named fields cleared, the
/// holes (`2..3`, `1B`, `29..2B`, `A7`) as they were.
pub fn reset_objectives(m: &mut crate::objective_queue::Manager) {
    let mut image = Image::new(m.raw.len(), 0);
    image.data.copy_from_slice(&m.raw);
    manager(&mut image, 0);
    m.raw.copy_from_slice(&image.data);
}

/// The SMS manager's part of `0x532830`: the 256 entries (`+0x5D20`, `0x1400`
/// bytes), the count, the pending count and `+1408` (`+0x7120`, 12 bytes)
/// and the last zone (`+0x7130`) are zeroed; the notification (`+0x712C`)
/// keeps what it held.
pub fn reset_messages(m: &mut crate::sms_manager::Manager) {
    m.entries.clear();
    m.pending = 0;
    m.last_zone = 0;
}

/// The part of `0x532830` the career's state holds: the progress rows
/// (`+0x7B00`, `0xC00` bytes), the stage (`+0x7AF8`), the eight stages'
/// blocks (`+0x72D8`), the event list (`+0x71C8`) and the opening's two
/// bytes (`+0x873E`, `+0x873F`). The task (`+0xC00`), the selected event,
/// the garage's SUV bytes and the car's own are not reset here.
pub fn reset_state(state: &mut crate::career::State) {
    state.stage = 0;
    state.entries.clear();
    state.progress = Default::default();
    state.listed.clear();
    state.opening_seen = false;
    state.opening_pending = false;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::objective_queue::{Globals, Manager, TICKS_PER_SECOND};

    #[test]
    fn the_runtime_resets_keep_the_holes() {
        use crate::career::{Entry, State};
        use crate::objective_queue::Manager;
        use crate::sms_manager::Manager as Messages;
        let mut m = Manager { raw: [0xA5; 400] };
        reset_objectives(&mut m);
        for hole in MANAGER_HOLES {
            assert_eq!(m.raw[hole], 0xA5);
        }
        assert_eq!(m.raw.iter().filter(|&&b| b == 0xA5).count(), 7);
        let mut messages = Messages::default();
        messages.append_plain(3);
        messages.last_zone = 9;
        messages.notification = 1;
        reset_messages(&mut messages);
        assert!(messages.entries.is_empty() && messages.last_zone == 0 && messages.pending == 0);
        assert_eq!(messages.notification, 1);
        let mut state = State {
            stage: 4,
            selected: 77,
            mission: true,
            ..State::default()
        };
        state.entries.push(Entry {
            hash: 1,
            kind: 1,
            state: 1,
        });
        state.listed.push(5);
        reset_state(&mut state);
        assert_eq!(
            (state.stage, state.entries.len(), state.listed.len()),
            (0, 0, 0)
        );
        assert!(!state.opening_seen && !state.opening_pending);
        assert_eq!((state.selected, state.mission), (77, true));
    }
}
