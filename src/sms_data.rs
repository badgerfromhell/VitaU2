//! The career's messages and their objectives, as the original files hold
//! them (item 70, research note N14, `tools/research-next/NEXT.md` "N14",
//! `n14_handover_spec.json` step 1, `n14_sms_spec.json`).
//!
//! - **The messages** (`GLOBALB.BUN` `0x34A17`, 20 bytes): 167 SMS
//!   definitions. `+0` the name's offset in the career pool (`0x34A1D`), `+2`
//!   the trigger, `+3` the folder, `+4` the automatic-popup byte, `+5` the
//!   sender's icon class (signed), `+8`, `+C`, `+10` three parameters
//!   (`+10` is the sender's language hash).
//! - **The generic rows** (`0x34A1B`, 24 bytes): 28 rows, the special
//!   places `career::Place` reads and, past those fields, what the
//!   message factory and the objective tasks read: `+8` the message's hash,
//!   `+C` the resource's, `+10` a signed time, `+14` the type and `+15`,
//!   `+16`, `+17` three signed selectors.
//! - **The resources** (`0x34A16`, 64 bytes): 30 objectives, the magazine
//!   covers and DVD shoots: the name, `+20` the event's hash, `+24` the type
//!   (1 and 3 a magazine, 2 and 4 a DVD), `+25` the stage, `+28` the title
//!   hash (also the history's key), `+2C` the zone, `+35` the active byte
//!   and `+3C` a rating threshold.
//!
//! The message factory is `0x5338C0` with its title switch (`0x533A38`,
//! `0x533A50`): a generic row becomes a retained message whose body and
//! subject keys are overridden. The keys are `bStringHash` of a name built
//! from the definition's own, except the case-sensitive prefix test the
//! original makes with `strlen(prefix) - 1` characters.
//!
//! The table below the title switch is the executable's (`SPEED2.EXE`'s
//! compiled constants) and is committed as a table.

use crate::career::{bstring_hash, career_container, chunk_in, NAMES};
use crate::language::Strings;

pub const MESSAGES_CHUNK: u32 = 0x0003_4A17;
pub const GENERIC_CHUNK: u32 = 0x0003_4A1B;
pub const RESOURCES_CHUNK: u32 = 0x0003_4A16;

const MESSAGE_BYTES: usize = 20;
const GENERIC_BYTES: usize = 24;
const RESOURCE_BYTES: usize = 64;

/// `0xC01A6F63`, `DEFAULT_STRING_ERROR`: what a hash with no translation
/// says (`0x4FF9D0` asked again with it).
pub const DEFAULT_STRING: u32 = 0xC01A_6F63;

/// The title hash a visual part's SMS uses (`0x533A38`, `0x533A50`), by the
/// generic row's first selector (`+15`): hoods, `VISUAL_PART_*`. Any other
/// part has none.
pub const VISUAL_TITLES: [(i8, u32); 5] = [
    (11, 0x028F_7092),
    (12, 0xBB03_4EA6),
    (13, 0x0294_D2A3),
    (22, 0x945E_9BC5),
    (62, 0x78DE_EA1C),
];

/// One SMS definition (`0x34A17`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessageDef {
    pub index: usize,
    /// Where the record sits in `GLOBALB.BUN`: the original's retained
    /// message points at it, so it is the message's identity.
    pub file_offset: usize,
    pub name: String,
    /// `bStringHash` of the name (`0x43DB50`).
    pub hash: u32,
    /// `+2`: what delivers it (see `sms_dispatch`).
    pub trigger: u8,
    /// `+3`, signed: its folder in the mailbox.
    pub folder: i8,
    /// `+4`: 1 when it pops up by itself.
    pub automatic_popup: u8,
    /// `+5`, signed: the sender's icon class.
    pub sender_class: i8,
    /// `+8`, `+C`, `+10`.
    pub parameters: [u32; 3],
}

/// A generic row (`0x34A1B`), past what `career::Place` holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GenericRow {
    pub index: usize,
    pub file_offset: usize,
    pub name: String,
    pub hash: u32,
    pub zone_hash: u32,
    /// `+4`.
    pub stage: i16,
    /// `+6`: the count it waits on (0 the 35 wins, 2 the encounters).
    pub kind: i8,
    /// `+7`: the count that fires it.
    pub threshold: i8,
    /// `+8`: the message it sends.
    pub message_hash: u32,
    /// `+C`: the resource it wants, 0 for none.
    pub resource_hash: u32,
    /// `+10`: its time, in seconds.
    pub seconds: i32,
    /// `+14`: 1 a visual reward, 2 a performance one, 3 and 4 a shoot,
    /// 4 the objective's own sort.
    pub kind14: u8,
    /// `+15`, `+16`, `+17`, signed: the reward's selectors.
    pub selectors: [i8; 3],
}

/// An objective resource (`0x34A16`).
#[derive(Clone, Debug, PartialEq)]
pub struct Resource {
    pub index: usize,
    pub file_offset: usize,
    pub name: String,
    /// `+20`.
    pub event_hash: u32,
    /// `+24`: 1 and 3 magazines, 2 and 4 DVDs.
    pub kind: u8,
    /// `+25`.
    pub stage: u8,
    /// `+28`: the title hash and the history's key.
    pub key: u32,
    /// `+2C`.
    pub zone_hash: u32,
    /// `+35`.
    pub active: u8,
    /// `+3C`: the visual rating it opens at.
    pub threshold: f32,
    pub raw: [u8; RESOURCE_BYTES],
}

/// The three tables.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MessageData {
    pub messages: Vec<MessageDef>,
    pub generic: Vec<GenericRow>,
    pub resources: Vec<Resource>,
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

impl MessageData {
    /// The records of `GLOBALB.BUN`'s first career container, or `None`
    /// without one.
    pub fn parse(globalb: &[u8]) -> Option<Self> {
        let container = career_container(globalb)?;
        let (pool_at, pool_size) = chunk_in(globalb, container, NAMES)?;
        let pool = globalb.get(pool_at..pool_at + pool_size)?;
        let name = |offset: u16| -> String {
            let text = pool.get(usize::from(offset)..).unwrap_or_default();
            let stop = text.iter().position(|&b| b == 0).unwrap_or(text.len());
            String::from_utf8_lossy(&text[..stop]).into_owned()
        };
        let rows = |id: u32, stride: usize| -> Vec<usize> {
            chunk_in(globalb, container, id).map_or_else(Vec::new, |(at, size)| {
                (0..size / stride).map(|i| at + i * stride).collect()
            })
        };
        let b = globalb;
        let messages = rows(MESSAGES_CHUNK, MESSAGE_BYTES)
            .into_iter()
            .enumerate()
            .filter_map(|(index, at)| {
                let label = name(u16_at(b, at)?);
                Some(MessageDef {
                    index,
                    file_offset: at,
                    hash: bstring_hash(&label),
                    name: label,
                    trigger: *b.get(at + 2)?,
                    folder: *b.get(at + 3)? as i8,
                    automatic_popup: *b.get(at + 4)?,
                    sender_class: *b.get(at + 5)? as i8,
                    parameters: [u32_at(b, at + 8)?, u32_at(b, at + 12)?, u32_at(b, at + 16)?],
                })
            })
            .collect();
        let generic = rows(GENERIC_CHUNK, GENERIC_BYTES)
            .into_iter()
            .enumerate()
            .filter_map(|(index, at)| {
                let label = name(u16_at(b, at)?);
                let zone = name(u16_at(b, at + 2)?);
                Some(GenericRow {
                    index,
                    file_offset: at,
                    hash: bstring_hash(&label),
                    name: label,
                    zone_hash: bstring_hash(&zone),
                    stage: u16_at(b, at + 4)? as i16,
                    kind: *b.get(at + 6)? as i8,
                    threshold: *b.get(at + 7)? as i8,
                    message_hash: u32_at(b, at + 8)?,
                    resource_hash: u32_at(b, at + 12)?,
                    seconds: u32_at(b, at + 16)? as i32,
                    kind14: *b.get(at + 20)?,
                    selectors: [
                        *b.get(at + 21)? as i8,
                        *b.get(at + 22)? as i8,
                        *b.get(at + 23)? as i8,
                    ],
                })
            })
            .collect();
        let resources = rows(RESOURCES_CHUNK, RESOURCE_BYTES)
            .into_iter()
            .enumerate()
            .filter_map(|(index, at)| {
                let raw: [u8; RESOURCE_BYTES] = b.get(at..at + RESOURCE_BYTES)?.try_into().ok()?;
                let stop = raw[..0x20].iter().position(|&c| c == 0).unwrap_or(0x20);
                Some(Resource {
                    index,
                    file_offset: at,
                    name: String::from_utf8_lossy(&raw[..stop]).into_owned(),
                    event_hash: u32_at(&raw, 0x20)?,
                    kind: raw[0x24],
                    stage: raw[0x25],
                    key: u32_at(&raw, 0x28)?,
                    zone_hash: u32_at(&raw, 0x2C)?,
                    active: raw[0x35],
                    threshold: f32::from_bits(u32_at(&raw, 0x3C)?),
                    raw,
                })
            })
            .collect();
        Some(MessageData {
            messages,
            generic,
            resources,
        })
    }

    /// `0x501310`: the first definition of a nonzero hash.
    pub fn message_by_hash(&self, hash: u32) -> Option<usize> {
        if hash == 0 {
            return None;
        }
        self.messages.iter().position(|m| m.hash == hash)
    }

    /// The first resource whose event is `hash` (`0x4FFF80`'s join).
    pub fn resource_by_event(&self, hash: u32) -> Option<usize> {
        self.resources.iter().position(|r| r.event_hash == hash)
    }
}

/// The keys of a message's subject and body (`0x5149C0`, `0x514B00`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Keys {
    pub body: u32,
    pub subject: u32,
    pub argument: u32,
    /// An override was given: the text is formatted with the argument.
    pub body_format: bool,
    pub subject_format: bool,
}

/// `strncmp(name, prefix, strlen(prefix) - 1) == 0`: the original's
/// prefix test leaves out the prefix's last character.
fn has_prefix(name: &str, prefix: &str) -> bool {
    let n = prefix.len() - 1;
    name.len() >= n && name.as_bytes()[..n] == prefix.as_bytes()[..n]
}

/// A retained message's keys: the override when it is nonzero, else the
/// definition's own `_SUBJECT` and `_BODY`. `SMS_CAR_UNLOCK_*` shares the
/// first car's subject and body; `ENGAGE_TIPS_AUTO*` shares one body.
pub fn message_keys(name: &str, body: u32, subject: u32, argument: u32) -> Keys {
    let car = has_prefix(name, "SMS_CAR_UNLOCK_");
    let auto = has_prefix(name, "ENGAGE_TIPS_AUTO");
    let ordinary_body = if car {
        bstring_hash("SMS_CAR_UNLOCK_1_BODY")
    } else if auto {
        bstring_hash("ENGAGE_TIPS_AUTO_BODY")
    } else {
        bstring_hash(&format!("{name}_BODY"))
    };
    let ordinary_subject = if car {
        bstring_hash("SMS_CAR_UNLOCK_1_SUBJECT")
    } else {
        bstring_hash(&format!("{name}_SUBJECT"))
    };
    Keys {
        body: if body != 0 { body } else { ordinary_body },
        subject: if subject != 0 {
            subject
        } else {
            ordinary_subject
        },
        argument,
        body_format: body != 0,
        subject_format: subject != 0,
    }
}

/// `bStringHash` continued from a seed (`0x43DB80`): the resource's title
/// seed extended with `_TITLE`.
pub fn hash_from(text: &str, seed: u32) -> u32 {
    text.bytes().fold(seed, |hash, byte| {
        hash.wrapping_mul(33).wrapping_add(u32::from(byte))
    })
}

/// The signed remainder `IDIV` gives (`0x5338C0` cycles its keys with it).
fn signed_rem(value: u32, divisor: i32) -> i32 {
    (value as i32).wrapping_rem(divisor)
}

/// What the factory made of a generic row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Branch {
    /// The resource's magazine keys.
    Magazine,
    /// Type 2: `SMS_PERF_GENERIC_n_*`.
    Performance,
    /// Type 1: `SMS_VISUAL_GENERIC_n_*`, titled by the part.
    Visual,
    /// Neither: appended with no overrides.
    Unsupported,
}

/// A factory result: the overrides, with the two counters moved on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Made {
    pub message: usize,
    pub branch: Branch,
    pub body: u32,
    pub subject: u32,
    pub argument: u32,
    pub counters: Counters,
}

/// The factory's two cycle counters (`0x86420C`, `0x864210`), kept as raw
/// words and read signed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counters {
    pub visual: u32,
    pub magazine: u32,
}

/// `0x5338C0`: a generic row's message and the overrides its resource and
/// type select, or `None` when the message hash resolves to nothing (the
/// original returns, the counters untouched). A resource that resolves
/// takes the magazine keys whatever the type.
pub fn make(data: &MessageData, row: &GenericRow, counters: Counters) -> Option<Made> {
    let message = data.message_by_hash(row.message_hash)?;
    let mut counters = counters;
    let (branch, body, subject, argument) =
        if let Some(r) = data.resource_by_event(row.resource_hash) {
            let n = signed_rem(counters.magazine, 2) + 1;
            counters.magazine = counters.magazine.wrapping_add(1);
            (
                Branch::Magazine,
                bstring_hash(&format!("SMS_MAG_GENERIC_BODY_{n}")),
                bstring_hash(&format!("SMS_MAG_GENERIC_SUBJ_{n}")),
                hash_from("_TITLE", data.resources[r].key),
            )
        } else if row.kind14 == 2 {
            let n = signed_rem(counters.visual, 3) + 1;
            counters.visual = counters.visual.wrapping_add(1);
            (
                Branch::Performance,
                bstring_hash(&format!("SMS_PERF_GENERIC_{n}_BODY")),
                bstring_hash(&format!("SMS_PERF_GENERIC_{n}_SUBJECT")),
                0,
            )
        } else if row.kind14 == 1 {
            let n = signed_rem(counters.visual, 5) + 1;
            counters.visual = counters.visual.wrapping_add(1);
            (
                Branch::Visual,
                bstring_hash(&format!("SMS_VISUAL_GENERIC_{n}_BODY")),
                bstring_hash(&format!("SMS_VISUAL_GENERIC_{n}_SUBJECT")),
                visual_title(row.selectors[0]),
            )
        } else {
            (Branch::Unsupported, 0, 0, 0)
        };
    Some(Made {
        message,
        branch,
        body,
        subject,
        argument,
        counters,
    })
}

/// The title hash a visual part's SMS is formatted with, 0 for a part with
/// none.
pub fn visual_title(part: i8) -> u32 {
    VISUAL_TITLES
        .iter()
        .find(|(p, _)| *p == part)
        .map_or(0, |(_, hash)| *hash)
}

/// `0x4FF9D0` asked twice: a hash's text, or the default string's.
pub fn resolve<'a>(strings: &'a Strings, hash: u32) -> &'a str {
    strings
        .get(hash)
        .or_else(|| strings.get(DEFAULT_STRING))
        .unwrap_or("")
}

/// `0x50C960`: the template with its `%s` replaced by the argument, which
/// the caller has copied into a 128-byte buffer (127 characters and the
/// terminator). Everything else is copied as it stands; `%%` is one `%`.
pub fn format_one(template: &str, argument: &str) -> String {
    let argument: String = argument.chars().take(127).collect();
    let mut out = String::with_capacity(template.len() + argument.len());
    let mut chars = template.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '%' {
            match chars.peek() {
                Some('s') => {
                    chars.next();
                    out.push_str(&argument);
                    continue;
                }
                Some('%') => {
                    chars.next();
                    out.push('%');
                    continue;
                }
                _ => {}
            }
        }
        out.push(c);
    }
    out
}

/// A retained message's text for a getter: with an override, the
/// override's text formatted with the argument's; without, the ordinary
/// key's text as it stands.
pub fn message_text(strings: &Strings, key: u32, format: bool, argument: u32) -> String {
    let text = resolve(strings, key);
    if format {
        format_one(text, resolve(strings, argument))
    } else {
        text.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GLOBALB: &str = "../nfsu2/GLOBAL/GLOBALB.BUN";
    const ENGLISH: &str = "../nfsu2/LANGUAGES/English.bin";

    fn data() -> Option<MessageData> {
        MessageData::parse(&std::fs::read(GLOBALB).ok()?)
    }

    /// A generic row's join to its message and resource, as `0x501310` and
    /// `0x4FFF80` make it.
    #[test]
    fn a_generic_row_joins_its_message_and_resource() {
        let Some(data) = data() else {
            return;
        };
        assert_eq!(data.message_by_hash(0), None);
        let mut joined = 0;
        for row in &data.generic {
            if data.message_by_hash(row.message_hash).is_some() {
                joined += 1;
            }
            if row.resource_hash != 0 {
                let found = data.resource_by_event(row.resource_hash);
                if let Some(r) = found {
                    assert_eq!(data.resources[r].event_hash, row.resource_hash);
                }
            }
        }
        assert!(joined > 0);
    }

    #[test]
    fn the_keys_follow_the_native_prefix_test() {
        // `strlen(prefix) - 1` characters: `SMS_CAR_UNLOCK` and `ENGAGE_TIPS_AUT`.
        assert!(has_prefix("SMS_CAR_UNLOCK_3", "SMS_CAR_UNLOCK_"));
        assert!(has_prefix("SMS_CAR_UNLOCKX", "SMS_CAR_UNLOCK_"));
        assert!(!has_prefix("SMS_CAR_UNLOC", "SMS_CAR_UNLOCK_"));
        let k = message_keys("SMS_CAR_UNLOCK_4", 0, 0, 0);
        assert_eq!(k.body, bstring_hash("SMS_CAR_UNLOCK_1_BODY"));
        assert_eq!(k.subject, bstring_hash("SMS_CAR_UNLOCK_1_SUBJECT"));
        let k = message_keys("ENGAGE_TIPS_AUTO_2", 0, 0, 0);
        assert_eq!(k.body, bstring_hash("ENGAGE_TIPS_AUTO_BODY"));
        assert_eq!(k.subject, bstring_hash("ENGAGE_TIPS_AUTO_2_SUBJECT"));
        let k = message_keys("SMS_X", 5, 0, 7);
        assert_eq!((k.body, k.body_format, k.subject_format), (5, true, false));
        assert_eq!(k.argument, 7);
    }

    #[test]
    fn a_magazine_message_formats_its_title() {
        let Ok(english) = std::fs::read(ENGLISH) else {
            return;
        };
        let strings = Strings::parse(&english);
        let key = bstring_hash("SMS_MAG_GENERIC_SUBJ_1");
        let title = hash_from("_TITLE", bstring_hash("MAGAZINE_SETUP_TUR"));
        assert_eq!(title, 0x3AF6_6B96);
        assert_eq!(
            message_text(&strings, key, true, title),
            "Turbo cover opportunity"
        );
        // Without an override the text is not formatted.
        assert_eq!(
            message_text(&strings, key, false, title),
            "%s cover opportunity"
        );
        assert_eq!(format_one("100%% %s %x", "A"), "100% A %x");
        let long = "x".repeat(200);
        assert_eq!(format_one("%s", &long).len(), 127);
    }
}
