//! The career's sponsors (N21, `tools/research-next/n21_sponsor_spec.json`):
//! when the post-race flow offers them (`0x4A4610`), which (`0x500610`,
//! `0x500670`, `0x5006D0`), and what signing one does (`0x532CF0`).
//!
//! After a race in a career's free roam (`0x850078` 1, no event of more
//! than one round running), at a stage past 1 with no sponsor yet signed
//! (the stage block's `+0xE8`), the popup opens when any of the stage's
//! offers qualifies. An offer is one of the stage config's sponsors
//! (`+0x08 + 4i`, `i` under the signed byte `+0x01`) whose ordinary wins
//! threshold (`+0x1C + 2i`) the stage's wins (its block's nonzero of the 35)
//! reach and whose reputation cutoff (the sponsor's `+0x0E`) is at or under
//! the previous stage's average (`0x5005E0`: `+0xE0 / +0xE4`, 0 with no
//! races). The popup lists the first `count` offers in the config's order,
//! not the qualifying ones (`0x5006D0` reads the index straight); in the
//! shipped data they are the same. Signing pays the sponsor's `+0x0C` once
//! and keeps it on the stage; a second confirm pays nothing. The visual
//! rating and the bank do not enter.
//!
//! The pages are `sponsor_pages` (N37): the intro, then the contract with its
//! logo row, the question and this module's signing. Signing also runs
//! `0x5284D0`, which clears the first set lock of the five garage slots
//! (`0x840ED8 + 0x7F8 i`, a slot's `+0x7F0` from the profile `0x83AD90`'s
//! `+0x5958`, read through the slot's pointer as `+0x7F4` by `0x495F70` and
//! `0x495FD0`): `career_garage::open_slots` counts them from the signed
//! sponsors.

use crate::career::{Sponsor, StageConfig};

/// `0x5005E0`: the previous stage's reputation average, `total / races`
/// with the count signed, 0 when it is not above 0; kept as the f32 both
/// callers store (`0x4A466F`, `0x4C157B`).
pub fn average(total: f32, races: u32) -> f32 {
    let count = races as i32;
    if count > 0 {
        (f64::from(total) / f64::from(count)) as f32
    } else {
        0.0
    }
}

/// `0x500670`'s comparison: the cutoff at or under the average. An
/// unordered average (NaN) qualifies nothing (`FCOMP`, `TEST AH,41`, `JP`).
pub fn cutoff_passes(cutoff: i16, average: f32) -> bool {
    f32::from(cutoff) <= average
}

/// The stage's offers: each config sponsor slot under its count, with its
/// sponsor found by hash and its wins threshold.
fn offers<'a>(
    config: &'a StageConfig,
    sponsors: &'a [Sponsor],
) -> impl Iterator<Item = (usize, Option<&'a Sponsor>, i16)> + 'a {
    let count = usize::try_from(config.offers.max(0)).unwrap_or(0).min(5);
    (0..count).map(move |i| {
        let hash = config.sponsors[i];
        let sponsor = (hash != 0)
            .then(|| sponsors.iter().find(|sponsor| sponsor.hash == hash))
            .flatten();
        (i, sponsor, config.offer_wins[i])
    })
}

/// `0x500610`: no sponsor signed, a config, and any offer whose wins
/// threshold the stage's wins reach.
pub fn ready(config: Option<&StageConfig>, sponsors: &[Sponsor], selected: u32, wins: u32) -> bool {
    let Some(config) = config else {
        return false;
    };
    selected == 0
        && offers(config, sponsors)
            .any(|(_, sponsor, needed)| sponsor.is_some() && i64::from(wins) >= i64::from(needed))
}

/// `0x500670`: how many offers qualify, by the wins and the cutoff.
pub fn eligible(config: &StageConfig, sponsors: &[Sponsor], wins: u32, average: f32) -> usize {
    offers(config, sponsors)
        .filter(|(_, sponsor, needed)| {
            sponsor.is_some_and(|sponsor| {
                i64::from(wins) >= i64::from(*needed) && cutoff_passes(sponsor.cutoff, average)
            })
        })
        .count()
}

/// The popup's rows (`0x4C1530` through `0x5006D0`): the config's first
/// `eligible` sponsors, by their index in the catalogue.
pub fn rows(
    config: &StageConfig,
    sponsors: &[Sponsor],
    wins: u32,
    average: f32,
) -> Vec<Option<usize>> {
    let count = eligible(config, sponsors, wins, average);
    config.sponsors[..count.min(5)]
        .iter()
        .map(|&hash| sponsors.iter().position(|sponsor| sponsor.hash == hash))
        .collect()
}

/// What the post-race flow is in when it asks (`0x4A4610`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flow {
    /// `0x850078`: 1 the career's free roam.
    pub mode: u32,
    /// An event is running and its round count is above 1.
    pub multi_round: bool,
}

/// `0x4A4610`: whether the popup opens.
pub fn popup(
    config: Option<&StageConfig>,
    sponsors: &[Sponsor],
    stage: i32,
    selected: u32,
    wins: u32,
    average: f32,
    flow: Flow,
) -> bool {
    if flow.mode != 1 || flow.multi_round || stage <= 1 {
        return false;
    }
    if !ready(config, sponsors, selected, wins) {
        return false;
    }
    config.is_some_and(|config| eligible(config, sponsors, wins, average) > 0)
}

/// What signing does (`0x532CF0`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Signing {
    pub selected: u32,
    pub bank: u32,
    pub paid: bool,
}

/// `0x532CF0`: a stage with a sponsor signed keeps it and pays nothing;
/// otherwise the sponsor's signing cash goes into the bank, wrapped as the
/// native add, and it is the stage's.
pub fn sign(sponsor: &Sponsor, selected: u32, bank: u32) -> Signing {
    if selected != 0 {
        return Signing {
            selected,
            bank,
            paid: false,
        };
    }
    Signing {
        selected: sponsor.hash,
        bank: bank.wrapping_add(i32::from(sponsor.signing) as u32),
        paid: true,
    }
}
