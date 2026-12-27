//! The free-roam HUD's lines that zoom in at the centre: the
//! neighbourhood's name on driving into it, and what a magazine's or a
//! DVD's shoot paid (`HUD_SingleRace.fng`).
//!
//! **The neighbourhood's name** (`0x4F4E70`, its update `0x4A9E70`): built
//! with a career's free-roam HUD alone (`0x4F90AB`), on the minimap's bit
//! (`hud_mask::TRACK_MAP`), so Explore Map Mode off hides it too. While the
//! mask holds it, a car's district (`career_districts::Tracker`, `+0x9B8`)
//! other than the last one shown is written on `Region_Message`, its
//! `ZoomIn` restarted from 0. The last starts at none with the HUD, which
//! the track loader builds at every load (`0x57F952`, `0x60A798`): the name
//! shows again out of a shop, a shoot or a race.
//!
//! **A shoot's reward** (`0x4F5060`, its update `0x4A9FF0`): the payment
//! (`0x541210`) hands its kind, cash and bonus to `0x4AC170`, kept through
//! the shoot's screens and the load after them. The line waits four of the
//! HUD's updates with the feature on, then writes `"%s%s: %$d"`
//! (`0x790994`) on `Cash_Reward`: "Bank Reward for Magazine" (kinds 1 and
//! 3) or "Bank Reward for DVD" (2 and 4), a space in French alone
//! (`0x7909A0`, the language's id 1), and the two sums together.
//!
//! `ZoomIn` runs 1800 ms: in by 300, held, out from 1720. **Ours**: a line
//! is drawn only while its script runs (the original keeps it at alpha 0
//! after), and its script stands at 300 through the hold, where no track
//! moves, so the screen's quads are kept over those frames.

use crate::feng::Changes;

/// `Region_Message` (`0x7984C8`).
pub const REGION: u32 = 0x8EB7_30A7;
/// `Cash_Reward` (`0x798504`).
pub const REWARD: u32 = 0x4910_6CE2;
/// "Bank Reward for Magazine" and "Bank Reward for DVD".
const MAGAZINE_KEY: u32 = 0xABA1_E56F;
const DVD_KEY: u32 = 0x2AB1_0D61;
/// `0x4AC188`: the HUD's updates before a reward shows.
const REWARD_UPDATES: u8 = 4;
/// `ZoomIn` (`0x790968`), its length and the span its look holds, ms.
const ZOOM_IN: u32 = crate::test_panel::ZOOM_IN;
const ZOOM_MS: f32 = 1800.0;
const HELD_MS: (f32, f32) = (300.0, 1720.0);

/// One line: its text and the second its script started.
#[derive(Clone, Debug, Default, PartialEq)]
struct Line(Option<(String, f32)>);

impl Line {
    fn start(&mut self, text: String, now: f32) {
        self.0 = Some((text, now));
    }

    /// The line's change on `object` while its script runs.
    fn changes(&self, object: u32, now: f32) -> Option<Changes> {
        let (text, start) = self.0.as_ref()?;
        let ms = ((now - start) * 1000.0).max(0.0);
        if ms >= ZOOM_MS {
            return None;
        }
        let ms = if (HELD_MS.0..=HELD_MS.1).contains(&ms) {
            HELD_MS.0
        } else {
            ms
        };
        let mut changes = Changes::default();
        changes.only = Some([object].into());
        let change = changes.by_hash.entry(object).or_default();
        change.hidden = Some(false);
        change.text = Some(text.clone());
        change.script = Some((ZOOM_IN, ms));
        Some(changes)
    }
}

/// The neighbourhood's name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RegionName {
    /// `+0x24`: the last district shown.
    last: u32,
    line: Line,
}

impl RegionName {
    /// `0x4A9E70`: while the map's bit holds, `key`, the car's district,
    /// starts the line when it is another than the last. Whether it did.
    pub fn update(
        &mut self,
        visible: bool,
        key: u32,
        now: f32,
        strings: &crate::language::Strings,
    ) -> bool {
        if !visible || key == 0 || key == self.last {
            return false;
        }
        self.last = key;
        self.line.start(strings.resolve(key).to_string(), now);
        true
    }

    /// The name's change while it shows.
    pub fn changes(&self, now: f32) -> Option<Changes> {
        self.line.changes(REGION, now)
    }
}

/// A shoot's reward.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShootReward {
    /// The shoot's kind (`+0x24`) and the sum, waiting to show
    /// (`0x83649C`, `0x8364A0..0x8364A8`).
    pending: Option<(u8, i32)>,
    /// `0x8364AC`.
    updates: u8,
    line: Line,
}

impl ShootReward {
    /// `0x4AC170`, a shoot of `kind` paid `total`, its cash and bonus.
    pub fn pay(&mut self, kind: u8, total: i32) {
        self.pending = Some((kind, total));
        self.updates = REWARD_UPDATES;
    }

    /// `0x4A9FF0`, one update of the HUD: whether the line started.
    pub fn update(
        &mut self,
        visible: bool,
        now: f32,
        strings: &crate::language::Strings,
        language: crate::language::Language,
    ) -> bool {
        if !visible {
            return false;
        }
        self.updates = self.updates.saturating_sub(1);
        if self.updates != 0 {
            return false;
        }
        let Some((kind, sum)) = self.pending.take() else {
            return false;
        };
        let key = match kind {
            1 | 3 => MAGAZINE_KEY,
            2 | 4 => DVD_KEY,
            _ => return false,
        };
        let space = if language == crate::language::Language::French {
            " "
        } else {
            ""
        };
        let text = format!(
            "{}{space}: {}",
            strings.resolve(key),
            crate::feng::money(sum.max(0) as u32)
        );
        self.line.start(text, now);
        true
    }

    /// The line's change while it shows.
    pub fn changes(&self, now: f32) -> Option<Changes> {
        self.line.changes(REWARD, now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::language::{Language, Strings};

    fn shown(changes: Option<Changes>, object: u32) -> Option<(String, f32)> {
        let changes = changes?;
        let change = &changes.by_hash[&object];
        Some((change.text.clone().unwrap(), change.script.unwrap().1))
    }

    /// A district once at its entry, not again while the car stays, held
    /// back while the map is hidden; a HUD built anew shows it again.
    #[test]
    fn a_neighbourhood_is_named_on_entering_it() {
        let strings = Strings::from_pairs(&[(1, "Fort Union"), (2, "Stadium")]);
        let mut name = RegionName::default();
        assert!(!name.update(true, 0, 0.0, &strings));
        assert!(name.update(true, 1, 1.0, &strings));
        assert_eq!(
            shown(name.changes(1.0), REGION),
            Some(("Fort Union".to_string(), 0.0))
        );
        for frame in 0..200 {
            assert!(!name.update(true, 1, 1.0 + frame as f32 / 30.0, &strings));
        }
        // Held at one look from 300 to 1720 ms, gone at 1800.
        for at in [1.31, 1.9, 2.71] {
            assert_eq!(shown(name.changes(at), REGION).unwrap().1, 300.0, "{at}");
        }
        assert!(shown(name.changes(2.75), REGION).unwrap().1 > 1720.0);
        assert!(name.changes(2.81).is_none());
        // The map hidden: kept for its return.
        assert!(!name.update(false, 2, 10.0, &strings));
        assert!(name.changes(10.0).is_none());
        assert!(name.update(true, 2, 11.0, &strings));
        assert_eq!(shown(name.changes(11.0), REGION).unwrap().0, "Stadium");
        name = RegionName::default();
        assert!(name.update(true, 2, 20.0, &strings));
    }

    /// Kept while hidden, shown on the fourth update with the feature on,
    /// once; both sums in one, the space French's.
    #[test]
    fn a_shoots_pay_shows_back_on_the_road() {
        let strings = Strings::from_pairs(&[
            (MAGAZINE_KEY, "Bank Reward for Magazine"),
            (DVD_KEY, "Bank Reward for DVD"),
        ]);
        let mut reward = ShootReward::default();
        reward.pay(1, 1_734);
        for frame in 0..50 {
            assert!(!reward.update(false, frame as f32, &strings, Language::English));
        }
        let starts: Vec<bool> = (0..8)
            .map(|frame| reward.update(true, 60.0 + frame as f32, &strings, Language::English))
            .collect();
        assert_eq!(starts.iter().position(|&started| started), Some(3));
        assert_eq!(starts.iter().filter(|&&started| started).count(), 1);
        assert_eq!(
            shown(reward.changes(63.0), REWARD),
            Some(("Bank Reward for Magazine: 1,734".to_string(), 0.0))
        );
        assert!(reward.changes(64.81).is_none());
        for (kind, language, text) in [
            (2, Language::English, "Bank Reward for DVD: 750"),
            (3, Language::French, "Bank Reward for Magazine : 750"),
            (4, Language::German, "Bank Reward for DVD: 750"),
        ] {
            reward.pay(kind, 750);
            while !reward.update(true, 100.0, &strings, language) {}
            assert_eq!(shown(reward.changes(100.0), REWARD).unwrap().0, text);
        }
    }

    fn package() -> Option<crate::feng::Package> {
        let raw = std::fs::read("../nfsu2/GLOBAL/InGameFreeRoam.bun").ok()?;
        let bundle = if raw.starts_with(b"JDLZ") {
            gizmo_nfs::compression::decompress(&raw).unwrap()
        } else {
            raw
        };
        let (_, body) = crate::feng::packages(&bundle)
            .into_iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("HUD_SingleRace.fng"))
            .unwrap();
        Some(crate::feng::Package::parse(&body))
    }

    /// The object and its script in the package, and the script's look the
    /// same over the hold.
    #[test]
    fn the_lines_are_the_packages() {
        let (Some(package), Some((fonts, strings))) =
            (package(), crate::feng::rest_check::fonts_and_strings())
        else {
            return;
        };
        for object in [REGION, REWARD] {
            let at = package
                .objects
                .iter()
                .position(|o| o.hash == object)
                .unwrap_or_else(|| panic!("{object:08X}"));
            assert_eq!(
                package.objects[at]
                    .script(ZOOM_IN)
                    .map(|script| script.length as f32),
                Some(ZOOM_MS)
            );
            let drawn = |ms: f32| {
                let mut changes = Changes::default();
                changes.only = Some([object].into());
                let change = changes.by_hash.entry(object).or_default();
                change.hidden = Some(false);
                change.text = Some("City Center".to_string());
                change.script = Some((ZOOM_IN, ms));
                crate::feng::quads(&package, &changes, &fonts, &strings)
                    .iter()
                    .map(|quad| (quad.corners, quad.colours))
                    .collect::<Vec<_>>()
            };
            let held = drawn(HELD_MS.0);
            assert!(!held.is_empty());
            assert_eq!(drawn(1000.0), held);
            assert_eq!(drawn(HELD_MS.1), held);
            assert_ne!(drawn(150.0), held);
        }
    }
}
