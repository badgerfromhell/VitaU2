//! The sponsor offer's two pages after a career race (N37, items 70 and 175;
//! `tools/research-next/n37_sponsor_spec.json`, `n37_assets_spec.json`):
//! `UI_SponsorPopup.fng`, the intro (`0x4C12E0`, `MESSAGE_BLURB`, no icon
//! list), then `UI_Sponsorship_new.fng`, the contract (`0x4EA790`,
//! `0x4C1530`), both in `GLOBAL/InGameRace.bun`, queued by `0x4F3EA0` after
//! the reward and before the menu when `0x4A4610` ([`crate::career_sponsor`])
//! says an offer stands.
//!
//! **The contract** is the pause screens' icon row (`FENG.md` 3.1) of the
//! stage's sponsors in the config's order, each row's logo `DECAL_ICON_<name>`
//! from `GLOBALB.BUN`, and under it what `0x4A5300` writes for the selected
//! one: its localized name (`SPONSOR_<name>`, `0x5129F0`) in `0xF13F76B4`, the
//! signing bonus (the signed short `+0xC`) in `0xF25B6BBA`, the per-race purse
//! (the unsigned short `+0x2`) in `0x195D8D22`, the stage's U.R.L. victory
//! cash (`0x500A40`) in `0x7D8E1791`, the required races (`SPONSOR_INFO_<name>`)
//! in `0xF13CEF3F`, and the terms (`SPONSOR_DETAILS_<name>`, its `^` line
//! breaks kept) wrapped to the width of `TERMS_1` across `TERMS_1..10`
//! (`0x5446F0`). X asks "Want to sign on with %s?" (`0x4C14C0`, on the
//! generic dialog it names, [`DIALOG`]); Yes signs (`0x532CF0`,
//! [`crate::career_sponsor::sign`]) and the queue moves on, No leaves the
//! contract up.

use crate::career::{Catalogue, Event, Sponsor};
use crate::career_progress::Career;
use crate::career_sponsor;
use crate::feng::{feng_hash, scroller, Changes, Font, IconRow, Package};
use crate::language::Strings;

/// The intro and the contract, in `GLOBAL/InGameRace.bun`.
pub const INTRO: &str = "UI_SponsorPopup.fng";
pub const CONTRACT: &str = "UI_Sponsorship_new.fng";
/// The contract's question, in `GLOBAL/InGameCommon.bun`.
pub const DIALOG: &str = "IG_GenericDialog_SMALL.fng";

/// The contract's objects the code writes (`0x4A5300`), by name hash.
pub const NAME: u32 = 0xF13F_76B4;
pub const SIGNING: u32 = 0xF25B_6BBA;
pub const URL_VICTORY: u32 = 0x7D8E_1791;
pub const REQUIRED: u32 = 0xF13C_EF3F;
pub const PER_RACE: u32 = 0x195D_8D22;
/// `TERMS_1` to `TERMS_10`.
pub const TERMS_LINES: usize = 10;

/// The logos' row's window each side of the template: `0x4A5300` (the
/// contract's refresh) and `0x495D30` (the crib's signed sponsors') each
/// write 120.0 into the scroller's `+0xCC` (the menu's `+0x118`, the scroller
/// at `+0x4C`, `0x552330`), where the pause screens keep 480. Only a slot
/// within 60 of `OPTION_MASTER`'s x draws, so the next sponsor's logo, 158
/// along, never does: the PC's Sponsorships page shows the one logo and
/// nothing over "2. BONUSES" (`tools/research-run229/REPORT.md` M4 c).
pub const LOGO_HALF_WINDOW: f32 = 60.0;

/// The dialog's strings: "Want to sign on with %s?" (`SPONSOR_ACCEPT`), Yes
/// (`UI_COMMON_YES`) and No (`UI_COMMON_NO`).
pub const QUESTION: u32 = 0x39DF_9562;
pub const YES: u32 = 0x8857_9775;
pub const NO: u32 = 0xBE50_3981;

/// One sponsor's row.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// The record's name, `STREETGLOW`.
    pub name: String,
    pub hash: u32,
    /// `+0xC`, signed.
    pub signing: i16,
    /// `+0x2`, unsigned.
    pub per_race: u16,
}

impl Row {
    pub fn of(sponsor: &Sponsor) -> Row {
        Row {
            name: sponsor.name.clone(),
            hash: sponsor.hash,
            signing: sponsor.signing,
            per_race: sponsor.event_cash,
        }
    }

    /// The row's logo, `DECAL_ICON_<name>` in `GLOBALB.BUN`.
    pub fn logo(&self) -> u32 {
        feng_hash(&format!("DECAL_ICON_{}", self.name))
    }

    /// The localized name, `SPONSOR_<name>` hashed (`0x5129F0` through
    /// `0x50B990`) and fetched with the default string where a file lacks
    /// it (`0x4FFA80` at `0x4A53A6`, printed at `0x4A53B7`).
    pub fn display(&self, strings: &Strings) -> String {
        strings
            .resolve_label(&format!("SPONSOR_{}", self.name))
            .to_string()
    }
}

/// An offer standing after a race: the stage's sponsors in order and the
/// stage's U.R.L. cash.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub stage: i32,
    pub rows: Vec<Row>,
    pub url_cash: u32,
}

/// `0x4A4610` for a career with `selected` the sponsor the stage has signed
/// (0 for none), after a race of `rounds` rounds in the career's session: the
/// rows `0x4C1530` lists, none when nothing is offered. A tournament's round
/// offers none, its last one too (the event `0x863470` still runs, its round
/// count `0x85EF4C` past 1).
pub fn offer(
    catalogue: &Catalogue,
    career: &Career,
    stage: i32,
    selected: u32,
    rounds: usize,
) -> Option<Offer> {
    let config = catalogue.stage(stage)?;
    let wins = career.block(stage).map_or(0, |block| block.progress().wins);
    let (total, races) = career
        .block(stage - 1)
        .map_or((0.0, 0), |block| (block.total, block.races));
    let average = career_sponsor::average(total, races);
    let flow = career_sponsor::Flow {
        mode: 1,
        multi_round: rounds > 1,
    };
    if !career_sponsor::popup(
        Some(config),
        &catalogue.sponsors,
        stage,
        selected,
        wins,
        average,
        flow,
    ) {
        return None;
    }
    let rows = career_sponsor::rows(config, &catalogue.sponsors, wins, average)
        .into_iter()
        .flatten()
        .map(|at| Row::of(&catalogue.sponsors[at]))
        .collect::<Vec<_>>();
    Some(Offer {
        stage,
        rows,
        url_cash: url_cash(&catalogue.events, stage),
    })
}

/// `0x500A40`: the cash of the first U.R.L. race (`+0x34` 2) of the stage
/// (`+0x37`), 0 with none. The scan starts from `0xFFFFFFFF` and a record
/// takes the cash only while that sentinel stands, so a first record that
/// holds the sentinel itself lets a later one through.
pub fn url_cash(events: &[Event], stage: i32) -> u32 {
    let mut cash = u32::MAX;
    for event in events {
        if i32::from(event.stage) == stage && event.category == 2 && cash == u32::MAX {
            cash = event.cash as u32;
        }
    }
    if cash == u32::MAX {
        0
    } else {
        cash
    }
}

/// The signing bonus, the per-race purse and the U.R.L. cash as the page's
/// number objects read them: plain decimal (`0x4A5300`).
pub fn money_texts(signing: i16, per_race: u16, url_cash: u32) -> [(u32, String); 3] {
    [
        (SIGNING, signing.to_string()),
        (URL_VICTORY, url_cash.to_string()),
        (PER_RACE, per_race.to_string()),
    ]
}

/// What Yes does (`0x532CF0`, [`career_sponsor::sign`]): the stage without a
/// sponsor takes this one and the bank gets its signing cash; a stage with
/// one keeps it and pays nothing.
pub fn sign(row: &Row, selected: u32, bank: u32) -> career_sponsor::Signing {
    career_sponsor::sign(
        &Sponsor {
            name: row.name.clone(),
            hash: row.hash,
            kinds: [0; 4],
            event_cash: row.per_race,
            signing: row.signing,
            cutoff: 0,
        },
        selected,
        bank,
    )
}

/// The terms broken to `max_width` (the font's own pixels, as `0x50BCE0`
/// wraps) at spaces, `^` ending a line (`^^` leaves a blank one), every
/// line; the page shows [`TERMS_LINES`] of them from its first
/// (`0x5446F0`, copied by `0x538080`; scrolled by `0x5448F0`).
pub fn terms_lines(text: &str, font: &Font, max_width: f32) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text.split('^') {
        let mut line = String::new();
        for word in paragraph.split(' ').filter(|word| !word.is_empty()) {
            let candidate = if line.is_empty() {
                word.to_string()
            } else {
                format!("{line} {word}")
            };
            if !line.is_empty() && font.text_width(&candidate) > max_width {
                lines.push(std::mem::take(&mut line));
                line = word.to_string();
            } else {
                line = candidate;
            }
        }
        lines.push(line);
    }
    lines
}

/// The selected row's terms as the page breaks them, every line.
pub fn terms_of(
    package: &Package,
    offer: &Offer,
    selected: usize,
    font: Option<&Font>,
    strings: &Strings,
) -> Vec<String> {
    let Some(row) = offer.rows.get(selected) else {
        return Vec::new();
    };
    let details = strings
        .label(&format!("SPONSOR_DETAILS_{}", row.name))
        .unwrap_or_default();
    let width = package
        .named("TERMS_1")
        .first()
        .map_or(362.0, |&at| package.objects[at].max_width as f32);
    match font {
        Some(font) => terms_lines(details, font, width),
        None => vec![details.to_string()],
    }
}

/// The most the terms' first line can be (`0x544880`: the total less the
/// ten shown).
pub fn terms_most(lines: usize) -> usize {
    lines.saturating_sub(TERMS_LINES)
}

/// The question the dialog asks of a row (`0x4C14C0`: `SPONSOR_ACCEPT` with
/// the localized name): as `0x558790` reads it (`0x4FF9D0`, then the
/// default string), the name in its `%s`.
pub fn question(strings: &Strings, row: &Row) -> String {
    crate::sms_data::format_one(strings.resolve(QUESTION), &row.display(strings))
}

/// The question's changes (`0x54C3D0`): its body, Yes and No with `yes` or
/// No focused and `pulse_ms` into its pulse.
pub fn question_changes(strings: &Strings, row: &Row, yes: bool, pulse_ms: f32) -> Changes {
    use crate::generic_dialog::{changes, Buttons, Dialog, Words};
    let dialog = Dialog {
        buttons: Buttons::Two(Words::Key(YES), Words::Key(NO)),
        focus: usize::from(!yes),
    };
    let word = |key: u32| strings.get(key).map(str::to_string);
    changes(&dialog, &question(strings, row), &word, pulse_ms)
}

/// Where the logos' row rests with row `at` selected, for the slide.
pub fn slide_target(package: &Package, at: usize) -> f32 {
    scroller::target(at, crate::feng::icon_master(package).1)
}

/// The contract's changes: the logos in `option_1..` slid to the selection,
/// the selected sponsor's name, money, required races and terms from line
/// `first` (clamped).
#[allow(clippy::too_many_arguments)]
pub fn contract_changes(
    package: &Package,
    offer: &Offer,
    selected: usize,
    slide: f32,
    pulse_ms: f32,
    font: Option<&Font>,
    strings: &Strings,
    first: usize,
) -> Changes {
    let icons = offer
        .rows
        .iter()
        .map(|row| IconRow {
            icon: row.logo(),
            label: row.display(strings),
        })
        .collect::<Vec<_>>();
    let selected = selected.min(icons.len().saturating_sub(1));
    let mut changes = crate::feng::icon_screen(package, &icons, selected, slide, None, pulse_ms);
    // The row in its narrow window. The PC's footage shows the resting logo
    // whole, so a slot in the window draws at full alpha: the edge ramp
    // (`0x50D8D0`, 0.8 of the slot's width) would hold it at 60 / 94.4
    // there, and whether the screen turns the ramp on is not traced.
    let (position, size) = crate::feng::icon_master(package);
    for (n, row) in icons.iter().enumerate() {
        let change = changes.object(&format!("option_{}", n + 1));
        match scroller::slot_within(n, selected, slide, position, size, LOGO_HALF_WINDOW) {
            Some(placed) => {
                change.hidden = Some(false);
                change.texture = Some(row.icon);
                change.position = Some(placed.centre);
                change.size = Some(placed.size);
                change.alpha = Some(255);
            }
            None => change.hidden = Some(true),
        }
    }
    let Some(row) = offer.rows.get(selected) else {
        return changes;
    };
    changes.by_hash.entry(NAME).or_default().text = Some(row.display(strings));
    for (hash, text) in money_texts(row.signing, row.per_race, offer.url_cash) {
        changes.by_hash.entry(hash).or_default().text = Some(text);
    }
    changes.by_hash.entry(REQUIRED).or_default().text = Some(
        strings
            .label(&format!("SPONSOR_INFO_{}", row.name))
            .unwrap_or_default()
            .to_string(),
    );
    let lines = terms_of(package, offer, selected, font, strings);
    let first = first.min(terms_most(lines.len()));
    for n in 1..=TERMS_LINES {
        changes.object(&format!("TERMS_{n}")).text =
            Some(lines.get(first + n - 1).cloned().unwrap_or_default());
    }
    changes
}

#[cfg(test)]
mod tests {
    use super::*;

    const GLOBALB: &str = "../nfsu2/GLOBAL/GLOBALB.BUN";
    const RACE: &str = "../nfsu2/GLOBAL/InGameRace.bun";
    const ENGLISH: &str = "../nfsu2/LANGUAGES/English.bin";

    fn package(name: &str) -> Option<Package> {
        let race = std::fs::read(RACE).ok()?;
        crate::feng::packages(&race)
            .into_iter()
            .find(|(each, _)| each.eq_ignore_ascii_case(name))
            .map(|(_, body)| Package::parse(&body))
    }

    /// The offer stands after a race of one round and after no round of a
    /// tournament (`0x4A4610`): stage 2's, on the last of the wins it asks
    /// for.
    #[test]
    fn a_tournament_s_rounds_offer_no_sponsor() {
        let Ok(globalb) = std::fs::read(GLOBALB) else {
            return;
        };
        let cat = Catalogue::parse(&globalb).expect("the career's tables");
        let won: Vec<u32> = cat
            .events
            .iter()
            .filter(|event| event.stage < 2 || (event.stage == 2 && event.category == 3))
            .map(|event| event.hash)
            .collect();
        let career = Career::replay(&cat, &won).0;
        assert_eq!(career.stage, 2);
        assert!(offer(&cat, &career, 2, 0, 1).is_some());
        for rounds in [2, 4] {
            assert_eq!(offer(&cat, &career, 2, 0, rounds), None);
        }
    }

    /// The contract on the real package: the first sponsor selected shows
    /// the name, the money, the required races and the terms in the
    /// package's `TERMS_N`, the rest of them empty, the logos in the row.
    #[test]
    fn the_contract_fills_its_objects() {
        let (Some(package), Ok(english), Ok(globalb)) = (
            package(CONTRACT),
            std::fs::read(ENGLISH),
            std::fs::read(GLOBALB),
        ) else {
            return;
        };
        let strings = Strings::parse(&english);
        let catalogue = Catalogue::parse(&globalb).expect("the catalogue");
        let config = catalogue.stage(2).expect("stage 2");
        let offer = Offer {
            stage: 2,
            rows: config
                .sponsors
                .iter()
                .filter_map(|&hash| catalogue.sponsors.iter().find(|s| s.hash == hash))
                .map(Row::of)
                .collect(),
            url_cash: url_cash(&catalogue.events, 2),
        };
        assert_eq!(offer.rows.len(), 5);
        assert_eq!(offer.url_cash, 1100);
        let globala = std::fs::read("../nfsu2/GLOBAL/GLOBALA.BUN").unwrap();
        let fonts = crate::feng::fonts(&globala);
        let font = fonts.get(&feng_hash("ConduitMdITC_TT21i"));
        let changes = contract_changes(&package, &offer, 0, 0.0, 0.0, font, &strings, 0);
        let text = |hash: u32| changes.by_hash[&hash].text.clone().unwrap();
        let first = &offer.rows[0];
        assert_eq!(text(NAME), first.display(&strings));
        assert_eq!(text(SIGNING), first.signing.to_string());
        assert_eq!(text(PER_RACE), first.per_race.to_string());
        assert_eq!(text(URL_VICTORY), "1100");
        assert!(!text(REQUIRED).is_empty());
        let terms = (1..=TERMS_LINES)
            .map(|n| text(feng_hash(&format!("TERMS_{n}"))))
            .collect::<Vec<_>>();
        assert!(terms[0].starts_with("DEAL TERMS:"), "{terms:?}");
        assert!(terms.iter().filter(|line| !line.is_empty()).count() >= 3);
        // The template (-146, -92) shows the selected logo alone, whole:
        // the next one, 158 along, is outside the 60 window and nothing
        // lies over "2. BONUSES".
        for n in 1..=5 {
            let slot = &changes.by_hash[&feng_hash(&format!("option_{n}"))];
            if n == 1 {
                assert_eq!(slot.texture, Some(offer.rows[0].logo()), "option_{n}");
                assert_eq!(slot.hidden, Some(false));
                assert_eq!(slot.position, Some([-146.0, -92.0]));
                assert_eq!(slot.alpha, Some(255));
            } else {
                assert_eq!(slot.hidden, Some(true), "option_{n}");
            }
        }
        // Halfway along a slide from the first to the second, neither is
        // within 60 of the template: the page shows no logo for that
        // moment, as the PC's footage does between two sponsors.
        let halfway = 0.5 * (slide_target(&package, 0) + slide_target(&package, 1));
        let sliding = contract_changes(&package, &offer, 1, halfway, 0.0, font, &strings, 0);
        for n in 1..=5 {
            let slot = &sliding.by_hash[&feng_hash(&format!("option_{n}"))];
            assert_eq!(slot.hidden, Some(true), "option_{n} halfway");
        }
        // The template hidden by the row's constructor (`0x54370A`); it
        // rests hidden here besides (its `Init` chains to `HIDE`).
        let master = package.named("OPTION_MASTER")[0];
        assert_eq!(
            changes.by_hash[&feng_hash("OPTION_MASTER")].hidden,
            Some(true)
        );
        assert!(!crate::feng::quads(&package, &changes, &fonts, &strings)
            .iter()
            .any(|quad| quad.object == master));
        // Before and after the screens drew the rest (`feng::rest_check`):
        // only where the rest moves or hides as the PC's.
        let failures =
            crate::feng::rest_check::unexplained(&package, &changes, &fonts, &strings, &[]);
        assert!(failures.is_empty(), "{failures:#?}");
    }

    /// Yes signs once: the cash into the bank, and a second Yes nothing.
    #[test]
    fn yes_signs_once() {
        let row = Row {
            name: "STREETGLOW".to_string(),
            hash: 0x1672_6F4F,
            signing: 1275,
            per_race: 900,
        };
        let first = sign(&row, 0, 5000);
        assert_eq!(
            (first.selected, first.bank, first.paid),
            (row.hash, 6275, true)
        );
        let again = sign(&row, first.selected, first.bank);
        assert_eq!(
            (again.selected, again.bank, again.paid),
            (row.hash, 6275, false)
        );
    }

    /// The wrap: words to the width, `^` ending a line, `^^` a blank one.
    #[test]
    fn the_terms_wrap_at_the_width() {
        let (Ok(globala), Ok(english)) = (
            std::fs::read("../nfsu2/GLOBAL/GLOBALA.BUN"),
            std::fs::read(ENGLISH),
        ) else {
            return;
        };
        let fonts = crate::feng::fonts(&globala);
        let font = fonts.get(&feng_hash("ConduitMdITC_TT21i")).expect("a font");
        let strings = Strings::parse(&english);
        let details = strings.label("SPONSOR_DETAILS_STREETGLOW").expect("terms");
        let lines = terms_lines(details, font, 362.0);
        assert_eq!(lines[0], "DEAL TERMS:");
        assert!(lines.iter().any(String::is_empty), "{lines:?}");
        for line in &lines {
            assert!(
                font.text_width(line) <= 362.0 || !line.contains(' '),
                "{line}"
            );
        }
    }
}
