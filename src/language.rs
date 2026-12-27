//! The game's text, by language hash: `LANGUAGES/<Language>.bin`, chunk
//! `0x00039000` (`tools/research-run43/lang.py`). The front end names every
//! label by `bStringHash` of its label (`PERF_PART_EN_MUFFLER`, `OPT_AUDIO`),
//! and a part's record carries the hash of its display name.
//!
//! The chunk is `[0x10][count][table offset][string offset]`, a conversion
//! table at `+0x10`, then `count` pairs of (hash, string offset) sorted by
//! hash, then the strings, each a byte string ended by a zero. The loader
//! (`0x5125B0`) keeps `+0x10` as the table (`0x8383DC`), and every fetch
//! (`0x512570`) widens the string through it (`0x50D3C0`, [`convert`]):
//! the table is `[u32 count][u16 count]`, a byte under `0x80` is itself, a
//! byte's entry of `0x80` or more is its character, an entry of 0 leaves
//! the byte as it is, and an entry under `0x80` is a lead: the next byte,
//! `0x80` or more, picks entry `lead * 0x80 + byte - 0x80`. A pair that
//! names nothing is `_`. The Latin files' tables put their few characters
//! past Latin-1 there (English's `0x81` is `’`, `0x82` `™`); Korean's 985
//! entries carry its Hangul in pairs.
//!
//! The languages are the executable's table at `0x7F7020` ([`Language`],
//! by its id, `0x7F70D0` the current one): its name, file and the texture
//! lists `0x4FF780` loads out of `LanguageTextures.bin`. On the PC the id
//! comes from the installer's registry (`0x5B76F0`, the names at
//! `0x7FCA08`) and the switch is `0x512360`. The Vita's own language
//! chooses it here ([`Language::from_system`], ours), and the settings'
//! Language row (ours: the PC has no such option).
//!
//! What the data can show ([`OFFERED`]): the eight Latin languages and
//! Korean. `Chinese.bin` and `Japanese.bin` carry their fonts (1,486 and
//! 981 glyphs, their textures in `LanguageTextures.bin`) but every one of
//! their 3,925 strings is empty, as is `Thailand.bin`'s, whose fonts hold
//! only Latin glyphs and which the executable's table does not name: the
//! PC's text in those languages was never shipped in this install.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

/// The game's text for one language.
#[derive(Clone, Debug, Default)]
pub struct Strings {
    text: HashMap<u32, String>,
    /// The letters past ASCII the file's table gives a single byte
    /// ([`Strings::file_bytes`]).
    singles: Vec<char>,
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    let b = bytes.get(at..at + 4)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    let b = bytes.get(at..at + 2)?;
    Some(u16::from_le_bytes([b[0], b[1]]))
}

/// The language chunk's id.
pub const STRINGS_CHUNK: u32 = 0x0003_9000;

/// `0xC01A6F63`, `DEFAULT_STRING_ERROR`: what a hash with no text says
/// (`0x4FFA80`, `0x4FFA50`, `0x515212`).
pub const DEFAULT_STRING: u32 = 0xC01A_6F63;

/// What a pair that names nothing becomes (`0x50D3C0`'s `0x5F`).
const UNNAMED: char = '_';

/// A string's bytes widened through a file's conversion table (`0x50D3C0`):
/// `table` is the table's entries, `count` of them after its count word.
/// `bytes` may run on past the string's zero (a file's callers pass the
/// rest of its chunk), so the text is sized by the string alone: sized by
/// `bytes`, every one of a file's 3,925 strings held a buffer the size of
/// the chunk's remainder, and v85 ran out of its 224 MiB heap at the front
/// end's first parse (runs 0342 to 0344).
pub fn convert(bytes: &[u8], table: &[u16]) -> String {
    let entry = |index: usize| table.get(index).copied().unwrap_or(0);
    let length = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    // A pair can widen to three bytes of UTF-8 from two, a single byte to
    // two from one: twice the string's bytes is never short.
    let mut out = String::with_capacity(2 * length);
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        at += 1;
        if byte == 0 {
            break;
        }
        if byte < 0x80 {
            out.push(char::from(byte));
            continue;
        }
        let code = match entry(usize::from(byte)) {
            0 => u32::from(byte),
            wide if wide >= 0x80 => u32::from(wide),
            lead => match bytes.get(at) {
                Some(&next) if next >= 0x80 => {
                    at += 1;
                    match entry(usize::from(lead) * 0x80 + usize::from(next) - 0x80) {
                        0 => UNNAMED as u32,
                        wide => u32::from(wide),
                    }
                }
                // A lead with no second byte: the original takes the next
                // byte all the same; a zero there ends the string here.
                Some(&next) => {
                    if next != 0 {
                        at += 1;
                    }
                    UNNAMED as u32
                }
                None => UNNAMED as u32,
            },
        };
        out.push(char::from_u32(code).unwrap_or(UNNAMED));
    }
    out.shrink_to_fit();
    out
}

impl Strings {
    /// The `0x39000` chunk out of a language file, each byte its own code
    /// point (Latin-1), as the port has read English: the callers that
    /// widen the text themselves (`sms_display`) read it so. Empty when it
    /// is not there.
    pub fn parse(bytes: &[u8]) -> Self {
        Self::parse_with(bytes, false)
    }

    /// The `0x39000` chunk out of a language file, each string widened
    /// through the file's table ([`convert`]), as the original fetches it:
    /// Korean's Hangul, English's `™`. Empty when it is not there.
    pub fn parse_wide(bytes: &[u8]) -> Self {
        Self::parse_with(bytes, true)
    }

    fn parse_with(bytes: &[u8], wide: bool) -> Self {
        let mut text = HashMap::new();
        let mut singles = Vec::new();
        let mut at = 0usize;
        while at + 8 <= bytes.len() {
            let (Some(id), Some(size)) = (u32_at(bytes, at), u32_at(bytes, at + 4)) else {
                break;
            };
            let size = size as usize;
            let Some(body) = bytes.get(at + 8..at + 8 + size) else {
                break;
            };
            if id == STRINGS_CHUNK {
                let (Some(header), Some(count), Some(table), Some(strings)) = (
                    u32_at(body, 0),
                    u32_at(body, 4),
                    u32_at(body, 8),
                    u32_at(body, 12),
                ) else {
                    break;
                };
                let header = header as usize;
                let entries = u32_at(body, header).unwrap_or(0) as usize;
                let conversion: Vec<u16> = (0..entries)
                    .map_while(|k| u16_at(body, header + 4 + 2 * k))
                    .collect();
                if wide {
                    singles = (0x80..0x100)
                        .filter_map(|byte| conversion.get(byte).copied())
                        .filter(|&letter| letter >= 0x80)
                        .filter_map(|letter| char::from_u32(u32::from(letter)))
                        .collect();
                }
                for index in 0..count as usize {
                    let at = table as usize + index * 8;
                    let (Some(hash), Some(offset)) = (u32_at(body, at), u32_at(body, at + 4))
                    else {
                        break;
                    };
                    let Some(tail) = body.get(strings as usize + offset as usize..) else {
                        continue;
                    };
                    let text_of = if wide {
                        convert(tail, &conversion)
                    } else {
                        let end = tail.iter().position(|&b| b == 0).unwrap_or(tail.len());
                        tail[..end].iter().map(|&byte| char::from(byte)).collect()
                    };
                    text.insert(hash, text_of);
                }
                break;
            }
            at += 8 + size;
        }
        Self { text, singles }
    }

    /// The text a hash names.
    pub fn get(&self, hash: u32) -> Option<&str> {
        self.text.get(&hash).map(String::as_str)
    }

    /// The text a label names (`bStringHash` of the label).
    pub fn label(&self, label: &str) -> Option<&str> {
        self.get(crate::car_materials::bstring_hash(label))
    }

    /// A hash's text as `0x4FFA80` and `0x4FFA50` read it: `0x4FF9D0`
    /// asked again with [`DEFAULT_STRING`] where the file lacks the hash
    /// (`0x4FFA8D`), and nothing where it lacks that too. No English is
    /// typed in its place.
    pub fn resolve(&self, hash: u32) -> &str {
        self.get(hash)
            .or_else(|| self.get(DEFAULT_STRING))
            .unwrap_or("")
    }

    /// [`Strings::resolve`] of a label's `bStringHash`.
    pub fn resolve_label(&self, label: &str) -> &str {
        self.resolve(crate::car_materials::bstring_hash(label))
    }

    /// A widened text's length in the file's own bytes, as `0x43DBB0`
    /// counts it: a letter is one, one the table gives no byte of its own
    /// two (a pair; Korean's rarer Hangul).
    pub fn file_bytes(&self, text: &str) -> usize {
        text.chars()
            .map(|c| match c {
                '\0'..='\u{FF}' => 1,
                _ if self.singles.contains(&c) => 1,
                _ => 2,
            })
            .sum()
    }

    /// Every hash with a text, for the tests over whole files.
    #[cfg(test)]
    pub fn hashes(&self) -> Vec<u32> {
        self.text.keys().copied().collect()
    }

    pub fn len(&self) -> usize {
        self.text.len()
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// Only the strings `hashes` name: a screen's own few, kept apart from
    /// the rest (the loading screen's).
    pub fn only(&self, hashes: impl IntoIterator<Item = u32>) -> Strings {
        Strings {
            text: hashes
                .into_iter()
                .filter_map(|hash| Some((hash, self.text.get(&hash)?.clone())))
                .collect(),
            singles: self.singles.clone(),
        }
    }

    /// Strings of the given texts, for tests that need a few words.
    #[cfg(test)]
    pub fn from_pairs(pairs: &[(u32, &str)]) -> Strings {
        Strings {
            text: pairs
                .iter()
                .map(|&(hash, text)| (hash, text.to_string()))
                .collect(),
            singles: Vec::new(),
        }
    }

    /// How many strings hold any text.
    pub fn written(&self) -> usize {
        self.text.values().filter(|text| !text.is_empty()).count()
    }
}

/// Whether a language file's strings hold text, out of its first 24 bytes:
/// the string chunk's size past its pool's start is more than a zero a
/// string. `Chinese.bin`'s and `Japanese.bin`'s pools are 3,928 bytes for
/// 3,925 strings.
pub fn has_text(head: &[u8]) -> bool {
    let (Some(id), Some(size), Some(count), Some(pool)) = (
        u32_at(head, 0),
        u32_at(head, 4),
        u32_at(head, 12),
        u32_at(head, 20),
    ) else {
        return false;
    };
    id == STRINGS_CHUNK && size.saturating_sub(pool) > count.saturating_add(count / 8)
}

/// One of the executable's languages (`0x7F7020`'s table: 16 bytes a row,
/// the id, its name, its file and its texture lists), by its id.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Language {
    English,
    French,
    German,
    Italian,
    Spanish,
    Dutch,
    Swedish,
    Danish,
    Korean,
    Chinese,
    Japanese,
}

/// The languages the original's data can show (the module's note), in the
/// executable's order: the settings' Language row's choices and the first
/// start's prompt's icons.
pub const OFFERED: [Language; 9] = [
    Language::English,
    Language::French,
    Language::German,
    Language::Italian,
    Language::Spanish,
    Language::Dutch,
    Language::Swedish,
    Language::Danish,
    Language::Korean,
];

/// [`OFFERED`]'s names in `0x7F7020`'s table: the Language row's choices
/// as the log and the settings file print them (the front end shows each
/// one's `LANG_*` text in its own fonts).
pub const OFFERED_NAMES: [&str; 9] = [
    "ENGLISH", "FRENCH", "GERMAN", "ITALIAN", "SPANISH", "DUTCH", "SWEDISH", "DANISH", "KOREAN",
];

impl Language {
    /// Every row of `0x7F7020`, by id.
    pub const ALL: [Language; 11] = [
        Language::English,
        Language::French,
        Language::German,
        Language::Italian,
        Language::Spanish,
        Language::Dutch,
        Language::Swedish,
        Language::Danish,
        Language::Korean,
        Language::Chinese,
        Language::Japanese,
    ];

    /// Its id (`0x7F70D0`'s value).
    pub fn id(self) -> u8 {
        self as u8
    }

    pub fn from_id(id: u8) -> Option<Language> {
        Language::ALL.get(usize::from(id)).copied()
    }

    /// Its name in `0x7F7020`'s table: the credits' file (`credits`) and
    /// the suffix a font's name drops ([`font_base_name`]).
    pub fn name(self) -> &'static str {
        match self {
            Language::English => "ENGLISH",
            Language::French => "FRENCH",
            Language::German => "GERMAN",
            Language::Italian => "ITALIAN",
            Language::Spanish => "SPANISH",
            Language::Dutch => "DUTCH",
            Language::Swedish => "SWEDISH",
            Language::Danish => "DANISH",
            Language::Korean => "KOREAN",
            Language::Chinese => "CHINESE",
            Language::Japanese => "JAPANESE",
        }
    }

    /// Its file under the game's folder (`LANGUAGES\<NAME>.BIN` in the
    /// table; the install's own spelling, the card's folder being the
    /// PC's).
    pub fn file(self) -> &'static str {
        match self {
            Language::English => "LANGUAGES/English.bin",
            Language::French => "LANGUAGES/French.bin",
            Language::German => "LANGUAGES/German.bin",
            Language::Italian => "LANGUAGES/Italian.bin",
            Language::Spanish => "LANGUAGES/Spanish.bin",
            Language::Dutch => "LANGUAGES/Dutch.bin",
            Language::Swedish => "LANGUAGES/Swedish.bin",
            Language::Danish => "LANGUAGES/Danish.bin",
            Language::Korean => "LANGUAGES/Korean.bin",
            Language::Chinese => "LANGUAGES/Chinese.bin",
            Language::Japanese => "LANGUAGES/Japanese.bin",
        }
    }

    /// Its name as the files give it (`LANG_ENGLISH` "ENGLISH",
    /// `LANG_KOREAN` "한국어"; every file holds the same nine), and the
    /// first start's icon for it, the texture of that name in `FrontB.lzc`
    /// (its flag).
    pub fn label(self) -> &'static str {
        match self {
            Language::English => "LANG_ENGLISH",
            Language::French => "LANG_FRENCH",
            Language::German => "LANG_GERMAN",
            Language::Italian => "LANG_ITALIAN",
            Language::Spanish => "LANG_SPANISH",
            Language::Dutch => "LANG_DUTCH",
            Language::Swedish => "LANG_SWEDISH",
            Language::Danish => "LANG_DANISH",
            Language::Korean => "LANG_KOREAN",
            Language::Chinese => "LANG_CHINESE",
            Language::Japanese => "LANG_JAPANESE",
        }
    }

    /// The first start's title art (`LS_LangSelect.fng`'s
    /// `LS_Select_Language_English.tga`; `FrontB.lzc` holds a Korean one
    /// beside it, "언어 선택", and no other).
    pub fn select_art(self) -> &'static str {
        match self {
            Language::Korean => "LS_Select_Language_Korean",
            _ => "LS_Select_Language_English",
        }
    }

    /// The speedometer's units the switch sets (`0x512360`: `0x83AA1A` is
    /// the language's not being English): KM/H in every other language.
    pub fn kmh(self) -> bool {
        self != Language::English
    }

    /// The digits' grouping and the decimal point the switch gives the
    /// printer (`0x512360` -> `0x43CB20`, `0x7EB3F1` and `0x7EB3F0`): French
    /// a space and a comma, German to Danish a full stop and a comma, the
    /// rest a comma and a full stop. Only `%$` reads them: the money.
    pub fn separators(self) -> (char, char) {
        match self {
            Language::French => (' ', ','),
            Language::German
            | Language::Italian
            | Language::Spanish
            | Language::Dutch
            | Language::Swedish
            | Language::Danish => ('.', ','),
            _ => (',', '.'),
        }
    }

    /// Its place in [`OFFERED`]: the Language row's value.
    pub fn choice(self) -> Option<usize> {
        OFFERED.iter().position(|&offered| offered == self)
    }

    /// The offered language at a Language row's value, English past the
    /// end.
    pub fn from_choice(value: f32) -> Language {
        let index = value.round().max(0.0) as usize;
        OFFERED.get(index).copied().unwrap_or(Language::English)
    }

    /// The language for the Vita's own (`sceAppUtilSystemParamGetInt`'s
    /// `SCE_SYSTEM_PARAM_ID_LANG`, `psp2/system_param.h`'s order), English
    /// where the game has no text for it (ours): Japanese and both
    /// Chinese have files without strings; Portuguese, Russian, Finnish,
    /// Norwegian, Polish and Turkish none at all. British English is
    /// English, its credits the UK's ([`Language::uk_from_system`]).
    pub fn from_system(param: i32) -> Language {
        let wanted = match param {
            1 | 18 => Language::English,
            2 => Language::French,
            3 => Language::Spanish,
            4 => Language::German,
            5 => Language::Italian,
            6 => Language::Dutch,
            9 => Language::Korean,
            13 => Language::Swedish,
            14 => Language::Danish,
            0 => Language::Japanese,
            10 | 11 => Language::Chinese,
            _ => Language::English,
        };
        if wanted.choice().is_some() {
            wanted
        } else {
            Language::English
        }
    }

    /// Whether the Vita's language is British English: the credits'
    /// `UK_ENGLISH.TXT` (`0x570A40`'s territory, the registry's "English
    /// UK" row 5).
    pub fn uk_from_system(param: i32) -> bool {
        param == 18
    }
}

/// A font's name as the original files it (`0x51BDC0`): the name cut
/// before the first `_<LANGUAGE>` that ends it, a language of `0x7F7020`'s
/// table, any case. So `conduitmditc_tt21i_korean` is found as
/// `conduitmditc_tt21i`, and `conduitmditc_tt14i_thailand`, a language the
/// table lacks, keeps its name.
pub fn font_base_name(name: &str) -> &str {
    for (at, _) in name.match_indices('_') {
        let rest = &name[at + 1..];
        if Language::ALL
            .iter()
            .any(|language| rest.eq_ignore_ascii_case(language.name()))
        {
            return &name[..at];
        }
    }
    name
}

/// The language the game shows now, by id; English until the start sets it.
static CURRENT: AtomicU8 = AtomicU8::new(0);
/// The Vita's own, as [`Language::from_system`] maps it: the Language
/// row's default.
static SYSTEM: AtomicU8 = AtomicU8::new(0);
/// The Vita's is British English ([`Language::uk_from_system`]).
static UK: AtomicBool = AtomicBool::new(false);

/// The language the game shows now.
pub fn current() -> Language {
    Language::from_id(CURRENT.load(Ordering::Relaxed)).unwrap_or(Language::English)
}

pub fn set_current(language: Language) {
    CURRENT.store(language.id(), Ordering::Relaxed);
}

/// The Vita's language as the game takes it.
pub fn system() -> Language {
    Language::from_id(SYSTEM.load(Ordering::Relaxed)).unwrap_or(Language::English)
}

pub fn set_system(language: Language, uk: bool) {
    SYSTEM.store(language.id(), Ordering::Relaxed);
    UK.store(uk, Ordering::Relaxed);
}

/// The credits' file for the language shown (`credits::file_name`):
/// English's British one on a Vita set to British English.
pub fn credits_uk() -> bool {
    UK.load(Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOT: &str = "../nfsu2";

    fn read(language: Language) -> Option<Vec<u8>> {
        std::fs::read(format!("{ROOT}/{}", language.file())).ok()
    }

    /// The pause menu's labels and a performance part's name, as
    /// `lang.py` prints them.
    #[test]
    fn the_english_labels_read() {
        let Some(bytes) = read(Language::English) else {
            return;
        };
        let strings = Strings::parse(&bytes);
        assert!(strings.len() > 3000, "{} strings", strings.len());
        assert_eq!(
            strings.label("MU_PAUSE_EXPLORE"),
            Some("Return to Explore Mode")
        );
        assert_eq!(strings.get(0xB349_93C9), Some("Options"));
        assert_eq!(strings.label("OPT_AUDIO"), Some("Audio"));
    }

    /// English's table widens its own codes: `0x82` is `™` ("EA GAMES™
    /// TRAX", Options' sixth row), `0x81` the apostrophe, and the
    /// Latin-1 letters stand.
    #[test]
    fn english_widens_through_its_table() {
        let Some(bytes) = read(Language::English) else {
            return;
        };
        let strings = Strings::parse_wide(&bytes);
        let trax = strings.get(0xDCFB_6B36).unwrap();
        assert_eq!(trax, "EA GAMES\u{2122} TRAX");
        assert!(strings.label("LANG_SPANISH") == Some("ESPAÑOL"));
        assert_eq!(strings.label("LANG_KOREAN"), Some("한국어"));
        // No string carries a byte the table left unnamed.
        assert!(strings.text.values().all(|text| !text.contains('\u{81}')));
    }

    /// A file's strings hold only their own text: v85's conversion sized
    /// each by the rest of the chunk, the heap gone at the front end's first
    /// parse (runs 0342 to 0344). Every language file's strings together
    /// hold no more than the file's size twice over.
    #[test]
    fn strings_hold_only_their_own_text() {
        let tail = [b'A', 0]
            .into_iter()
            .chain([b'x'; 100_000])
            .collect::<Vec<u8>>();
        let text = convert(&tail, &[]);
        assert_eq!(text, "A");
        assert!(text.capacity() <= 4, "{}", text.capacity());
        for language in Language::ALL {
            let Some(bytes) = read(language) else {
                continue;
            };
            let strings = Strings::parse_wide(&bytes);
            let held: usize = strings.text.values().map(String::capacity).sum();
            assert!(
                held <= 2 * bytes.len(),
                "{}: {held} bytes held for a {} byte file",
                language.file(),
                bytes.len()
            );
        }
    }

    /// Every language file the install has parses: the same 3,925 hashes
    /// as `Labels.bin`, the offered ones with text in nearly every string,
    /// Chinese and Japanese (and Thai, which `0x7F7020` does not name)
    /// with none; every pair a table entry (no `_` made by the
    /// conversion that the raw bytes did not have).
    #[test]
    fn every_language_file_parses() {
        let Ok(labels) = std::fs::read(format!("{ROOT}/LANGUAGES/Labels.bin")) else {
            return;
        };
        let labels = Strings::parse_wide(&labels);
        assert_eq!(labels.len(), 3925);
        let mut files: Vec<(String, Vec<u8>)> = Language::ALL
            .iter()
            .filter_map(|&language| Some((language.file().to_string(), read(language)?)))
            .collect();
        for extra in ["LANGUAGES/Thailand.bin", "LANGUAGES/Largest.bin"] {
            if let Ok(bytes) = std::fs::read(format!("{ROOT}/{extra}")) {
                files.push((extra.to_string(), bytes));
            }
        }
        assert_eq!(files.len(), 13);
        for (file, bytes) in &files {
            let strings = Strings::parse_wide(bytes);
            assert_eq!(strings.len(), 3925, "{file}");
            for hash in labels.text.keys() {
                assert!(strings.get(*hash).is_some(), "{file}: {hash:08X}");
            }
            let offered = OFFERED
                .iter()
                .any(|language| language.file() == file.as_str());
            let written = strings.written();
            if offered || file.ends_with("Largest.bin") {
                assert!(written > 3700, "{file}: {written}");
                assert!(has_text(bytes), "{file}");
            } else {
                assert_eq!(written, 0, "{file}");
                assert!(!has_text(bytes), "{file}");
            }
            let underscores: usize = strings.text.values().map(|t| t.matches('_').count()).sum();
            let raw = bytes.iter().filter(|&&b| b == b'_').count();
            assert!(underscores <= raw, "{file}: {underscores} > {raw}");
        }
    }

    /// Korean's 985-entry table carries its Hangul in pairs: its Options,
    /// Gameplay and the language's own name.
    #[test]
    fn korean_reads_its_hangul() {
        let Some(bytes) = read(Language::Korean) else {
            return;
        };
        let strings = Strings::parse_wide(&bytes);
        assert_eq!(strings.label("OPT_GAMEPLAY"), Some("게임플레이"));
        assert_eq!(strings.label("OPT_GAMEPLAY_SPEEDO_UNITS"), Some("속도계"));
        assert_eq!(strings.label("LANG_KOREAN"), Some("한국어"));
        assert_eq!(strings.label("LANG_ENGLISH"), Some("ENGLISH"));
        let hangul = strings
            .text
            .values()
            .flat_map(|text| text.chars())
            .filter(|c| ('\u{AC00}'..='\u{D7A3}').contains(c))
            .collect::<std::collections::HashSet<_>>();
        assert!(hangul.len() > 800, "{}", hangul.len());
    }

    /// The fonts a language draws its strings in hold their characters:
    /// every Latin file's in `conduitmditc_tt14i` and GLOBALA's
    /// `conduitmditc_tt21i` but the few the original lacks too (`’`, `…`,
    /// `“`, `”`, `„`, `–`, `œ` in the 14-point font), and Korean's in its
    /// own two, all but `꺾` (one word, "turn") and the PC's `©` and `Ñ`.
    /// English's one `0x85`, the PC code page's ellipsis, its table keeps
    /// as `U+0085`, which no font has.
    #[test]
    fn each_language_s_fonts_hold_its_text() {
        let Ok(globala) = std::fs::read(format!("{ROOT}/GLOBAL/GLOBALA.BUN")) else {
            return;
        };
        let lacking_14 = "’…“”„–œ\u{85}";
        let lacking_21 = "–\u{85}";
        for language in OFFERED {
            let Some(bytes) = read(language) else {
                continue;
            };
            let strings = Strings::parse_wide(&bytes);
            let fonts = crate::feng::fonts_with_language(&globala, &bytes);
            let mut used: Vec<char> = strings
                .text
                .values()
                .flat_map(|text| text.chars())
                .filter(|&c| c >= ' ' && c != '\u{a0}')
                .collect();
            used.sort_unstable();
            used.dedup();
            for font_name in ["conduitmditc_tt14i", "conduitmditc_tt21i"] {
                let font = &fonts[&crate::feng::feng_hash(font_name)];
                let missing: String = used
                    .iter()
                    .filter(|&&c| !font.glyphs.contains_key(&(c as u32 as u16)))
                    .collect();
                let allowed = match (language, font_name) {
                    (Language::Korean, _) => "꺾©Ñ…",
                    (_, "conduitmditc_tt14i") => lacking_14,
                    _ => lacking_21,
                };
                // Korean's LANG_KOREAN is the only Hangul a Latin file has.
                let missing: String = missing
                    .chars()
                    .filter(|c| !allowed.contains(*c) && !"한국어맷".contains(*c))
                    .collect();
                assert!(missing.is_empty(), "{language:?} {font_name}: {missing:?}");
            }
        }
    }

    #[test]
    fn a_pair_that_names_nothing_is_an_underscore() {
        let mut table = vec![0u16; 0x100 + 0x80];
        table[0x81] = 0x2019;
        table[0x82] = 2;
        table[0x100 + 5] = 0xD55C;
        assert_eq!(convert(b"a\x81b\0junk", &table), "a\u{2019}b");
        assert_eq!(convert(b"\x82\x85!", &table), "\u{D55C}!");
        assert_eq!(convert(b"\x82\x86", &table), "_");
        assert_eq!(convert(b"\x82A", &table), "_");
        assert_eq!(convert(b"\x82", &table), "_");
        // An entry of 0 leaves the byte: Latin-1.
        assert_eq!(convert(b"\xe9", &table), "é");
    }

    #[test]
    fn a_font_drops_its_language() {
        assert_eq!(
            font_base_name("conduitmditc_tt21i_korean"),
            "conduitmditc_tt21i"
        );
        assert_eq!(
            font_base_name("CONDUITMDITC_TT14I_JAPANESE"),
            "CONDUITMDITC_TT14I"
        );
        assert_eq!(
            font_base_name("conduitmditc_tt14i_thailand"),
            "conduitmditc_tt14i_thailand"
        );
        assert_eq!(font_base_name("font_arial12"), "font_arial12");
        assert_eq!(font_base_name("lcd_let48"), "lcd_let48");
    }

    /// The Vita's languages: those with text as they are, the rest
    /// English.
    #[test]
    fn the_vita_s_language_falls_back_to_english() {
        assert_eq!(Language::from_system(1), Language::English);
        assert_eq!(Language::from_system(18), Language::English);
        assert_eq!(Language::from_system(2), Language::French);
        assert_eq!(Language::from_system(4), Language::German);
        assert_eq!(Language::from_system(9), Language::Korean);
        assert_eq!(Language::from_system(14), Language::Danish);
        for unshown in [0, 7, 8, 10, 11, 12, 15, 16, 17, 19, -1, 99] {
            assert_eq!(
                Language::from_system(unshown),
                Language::English,
                "{unshown}"
            );
        }
        assert!(Language::uk_from_system(18) && !Language::uk_from_system(1));
        for (k, language) in OFFERED.iter().enumerate() {
            assert_eq!(language.choice(), Some(k));
            assert_eq!(Language::from_choice(k as f32), *language);
        }
        assert_eq!(Language::from_choice(42.0), Language::English);
        assert_eq!(Language::Chinese.choice(), None);
        for (language, name) in OFFERED.iter().zip(OFFERED_NAMES) {
            assert_eq!(language.name(), name);
        }
    }

    #[test]
    fn the_switch_sets_units_and_separators() {
        assert!(!Language::English.kmh() && Language::Korean.kmh() && Language::German.kmh());
        assert_eq!(Language::English.separators(), (',', '.'));
        assert_eq!(Language::French.separators(), (' ', ','));
        assert_eq!(Language::Danish.separators(), ('.', ','));
        assert_eq!(Language::Korean.separators(), (',', '.'));
    }

    /// A source's text before its tests, which ask for missing keys on
    /// purpose.
    fn before_tests(text: &str) -> &str {
        text.find("#[cfg(test)]\nmod tests")
            .map_or(text, |at| &text[..at])
    }

    fn is_ident(byte: u8) -> bool {
        byte.is_ascii_alphanumeric() || byte == b'_'
    }

    fn skip_space(bytes: &[u8], mut at: usize) -> usize {
        while bytes.get(at).is_some_and(|byte| byte.is_ascii_whitespace()) {
            at += 1;
        }
        at
    }

    /// A label literal at `at` (just past its opening quote): its text and
    /// the index past the closing quote, when it is a label's shape.
    fn label_literal(text: &str, at: usize) -> Option<(&str, usize)> {
        let end = at + text[at..].find('"')?;
        let name = &text[at..end];
        let bytes = name.as_bytes();
        (bytes.first()?.is_ascii_alphabetic() && bytes.iter().all(|&byte| is_ident(byte)))
            .then_some((name, end + 1))
    }

    /// A hash literal at `at` (`0x` and hex digits with `_`), and the index
    /// past it.
    fn hash_literal(text: &str, at: usize) -> Option<(u32, usize)> {
        let rest = text.get(at..)?.strip_prefix("0x")?;
        let len = rest
            .bytes()
            .take_while(|&byte| byte.is_ascii_hexdigit() || byte == b'_')
            .count();
        let digits: String = rest[..len].chars().filter(|&c| c != '_').collect();
        Some((u32::from_str_radix(&digits, 16).ok()?, at + 2 + len))
    }

    /// A constant's path at `at` (`module::NAME`, `crate::` aside, or a
    /// bare `NAME`), its module and name, and the index past it.
    fn const_path(text: &str, at: usize) -> Option<(Option<&str>, &str, usize)> {
        let len = text[at..]
            .bytes()
            .take_while(|&byte| is_ident(byte) || byte == b':')
            .count();
        let path = text[at..at + len].trim_start_matches("crate::");
        let (module, name) = match path.rsplit_once("::") {
            Some((module, name)) => (Some(module.rsplit("::").next()?), name),
            None => (None, path),
        };
        let bytes = name.as_bytes();
        (bytes.first()?.is_ascii_uppercase()
            && bytes
                .iter()
                .all(|&byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_'))
        .then_some((module, name, at + len))
    }

    /// A module's `const NAME: u32 = 0x..;` and `const NAME: &str =
    /// "..";` (or `= label("..")`), as hashes.
    fn constants(text: &str) -> HashMap<String, u32> {
        let mut out = HashMap::new();
        let mut from = 0;
        while let Some(found) = text[from..].find("const ") {
            let at = from + found + "const ".len();
            from = at;
            let Some(colon) = text[at..].find(':') else {
                break;
            };
            let name = &text[at..at + colon];
            if !name.bytes().all(|byte| is_ident(byte)) {
                continue;
            }
            let Some(equals) = text[at..].find(" = ") else {
                break;
            };
            let value = at + equals + " = ".len();
            let hash = if let Some((hash, _)) = hash_literal(text, value) {
                Some(hash)
            } else if let Some(rest) = text[value..].strip_prefix("label(\"") {
                label_literal(rest, 0).map(|(label, _)| crate::car_materials::bstring_hash(label))
            } else if text[value..].starts_with('"') {
                label_literal(text, value + 1)
                    .map(|(label, _)| crate::car_materials::bstring_hash(label))
            } else {
                None
            };
            if let Some(hash) = hash {
                out.insert(name.to_string(), hash);
            }
        }
        out
    }

    /// Every key the port's sources ask the language for at a call, by the
    /// shapes they ask in: a label literal to `label(..)` (`Strings::label`
    /// and the closures and `const fn`s of that name), to `shop_text` or
    /// in a `let label = ..;`; a hash literal or a named constant to a
    /// `strings`, `english` or `language` `.get(..)` or `.label(..)`, or a
    /// hash to a `word(..)`. Each as (module, line, key as written, hash).
    fn asked_keys(sources: &[(String, String)]) -> Vec<(String, usize, String, u32)> {
        let consts: HashMap<&str, HashMap<String, u32>> = sources
            .iter()
            .map(|(module, text)| (module.as_str(), constants(text)))
            .collect();
        let resolve = |module: &str, path: Option<&str>, name: &str| {
            let here = path.unwrap_or(module);
            consts
                .get(here)
                .and_then(|map| map.get(name))
                .copied()
                .or_else(|| {
                    let mut all = consts.values().filter_map(|map| map.get(name));
                    let first = all.next().copied();
                    all.all(|&other| Some(other) == first)
                        .then_some(first)
                        .flatten()
                })
        };
        let hash = crate::car_materials::bstring_hash;
        let mut out = Vec::new();
        for (module, text) in sources {
            let bytes = text.as_bytes();
            let line = |at: usize| text[..at].matches('\n').count() + 1;
            let mut push = |at: usize, key: &str, value: u32| {
                out.push((module.clone(), line(at), key.to_string(), value));
            };
            let occurrences = |needle: &'static str| {
                text.match_indices(needle)
                    .map(|(at, _)| at)
                    .filter(|&at| at == 0 || !is_ident(bytes[at - 1]))
                    .map(move |at| at + needle.len())
            };
            for at in occurrences("label(") {
                let at = skip_space(bytes, at);
                if bytes.get(at) == Some(&b'"') {
                    if let Some((name, end)) = label_literal(text, at + 1) {
                        if bytes.get(skip_space(bytes, end)) == Some(&b')') {
                            push(at, name, hash(name));
                        }
                    }
                }
            }
            for at in occurrences("shop_text(") {
                let mut at = skip_space(bytes, at);
                at += usize::from(bytes.get(at) == Some(&b'&'));
                let Some(rest) = text[at..].strip_prefix("strings,") else {
                    continue;
                };
                let at = skip_space(bytes, text.len() - rest.len());
                if bytes.get(at) == Some(&b'"') {
                    if let Some((name, _)) = label_literal(text, at + 1) {
                        push(at, name, hash(name));
                    }
                }
            }
            for receiver in ["strings", "english", "language"] {
                for method in [".get(", ".label("] {
                    let needle = format!("{receiver}{method}");
                    for (at, _) in text.match_indices(&needle) {
                        if at > 0 && is_ident(bytes[at - 1]) {
                            continue;
                        }
                        let at = skip_space(bytes, at + needle.len());
                        if let Some((value, end)) = hash_literal(text, at) {
                            if bytes.get(skip_space(bytes, end)) == Some(&b')') {
                                push(at, &text[at..end], value);
                            }
                        } else if let Some((path, name, end)) = const_path(text, at) {
                            if bytes.get(end) != Some(&b')') {
                                continue;
                            }
                            let value = resolve(module, path, name).unwrap_or_else(|| {
                                panic!("{module}:{}: {name} not a constant found", line(at))
                            });
                            push(at, &text[at..end], value);
                        }
                    }
                }
            }
            for at in occurrences("word(") {
                let at = skip_space(bytes, at);
                if let Some((value, end)) = hash_literal(text, at) {
                    if bytes.get(skip_space(bytes, end)) == Some(&b',') {
                        push(at, &text[at..end], value);
                    }
                }
            }
            for (at, _) in text.match_indices("let label = ") {
                let mut depth = 0i32;
                let mut index = at + "let label = ".len();
                while let Some(&byte) = bytes.get(index) {
                    match byte {
                        b'(' | b'[' | b'{' => depth += 1,
                        b')' | b']' | b'}' => depth -= 1,
                        b';' if depth <= 0 => break,
                        b'"' => {
                            let Some(close) = text[index + 1..].find('"') else {
                                break;
                            };
                            if let Some((name, _)) = label_literal(text, index + 1) {
                                // A label's shape, not a `format!`'s "B".
                                if name.contains('_')
                                    && name.bytes().all(|byte| !byte.is_ascii_lowercase())
                                {
                                    push(index, name, hash(name));
                                }
                            }
                            index += close + 1;
                        }
                        _ => {}
                    }
                    index += 1;
                }
            }
        }
        out
    }

    /// Every key the port asks the language for at a call is in every
    /// language file (`asked_keys`): a key in none of them is drawn as its
    /// English stand-in or its name in every language, as `TUNING_TORQUE`
    /// was on the dyno's chart (`LABEL_TUNING_TORQUE`, `0x53D0A0`); its
    /// Results' `KMH` and `MPH`, asked through a closure of their own, were
    /// `DYNO_KMH` and `HUD_MPH` (`0x54A970`).
    #[test]
    fn every_key_asked_is_in_the_files() {
        let Some(english) = read(Language::English) else {
            return;
        };
        let english = Strings::parse(&english);
        let mut sources: Vec<(String, String)> = std::fs::read_dir("src")
            .unwrap()
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "rs"))
            .map(|path| {
                let module = path.file_stem().unwrap().to_string_lossy().into_owned();
                let text = std::fs::read_to_string(&path).unwrap();
                (module, before_tests(&text).to_string())
            })
            .collect();
        sources.sort();
        assert!(sources.iter().any(|(module, _)| module == "main"));
        let asked = asked_keys(&sources);
        assert!(asked.len() > 150, "{} keys asked", asked.len());
        let missing: Vec<String> = asked
            .iter()
            .filter(|(.., hash)| english.get(*hash).is_none())
            .map(|(module, line, key, hash)| format!("{module}.rs:{line} {key} {hash:08X}"))
            .collect();
        assert!(
            missing.is_empty(),
            "in no language file:\n{}",
            missing.join("\n")
        );
        for language in Language::ALL {
            let Some(bytes) = read(language) else {
                continue;
            };
            let strings = Strings::parse(&bytes);
            let lacking: Vec<&str> = asked
                .iter()
                .filter(|(.., hash)| strings.get(*hash).is_none())
                .map(|(_, _, key, _)| key.as_str())
                .collect();
            assert!(lacking.is_empty(), "{}: {lacking:?}", language.file());
        }
    }

    /// The walk finds each shape it reads.
    #[test]
    fn the_walk_reads_each_shape() {
        let text = "const NAME: u32 = 0x0000_F770;\n\
            fn f() { strings.label(\"LABEL_TORQUE\"); shop_text(&strings, \"OK\");\n\
            strings.get(0x38D5_48D2); english.get(NAME); word(0x5B81_D613, \"Nm\");\n\
            let label = if a { \"DYNO_KMH\" } else { \"HUD_MPH\" }; mylabel(\"NO\");\n\
            let label = format!(\"{} ({})\", a, if b { \"B\" } else { \"F\" }); }";
        let asked = asked_keys(&[("m".to_string(), text.to_string())]);
        let keys: Vec<&str> = asked.iter().map(|(_, _, key, _)| key.as_str()).collect();
        assert_eq!(
            keys,
            [
                "LABEL_TORQUE",
                "OK",
                "0x38D5_48D2",
                "NAME",
                "0x5B81_D613",
                "DYNO_KMH",
                "HUD_MPH"
            ]
        );
        let bstring = crate::car_materials::bstring_hash;
        assert_eq!(asked[0].3, bstring("LABEL_TORQUE"));
        assert_eq!(asked[3].3, 0xF770);
        assert_eq!(asked[5].3, bstring("DYNO_KMH"));
    }
}
