//! The cash pickups' line over the bank (`tools/research-rewards/
//! PICKUP_HUD.md`, research name N42's bank part).
//!
//! **The original's**: a pickup pays through `0x528370`, which, with a
//! player, calls `0x4AC1B0(amount)` on its HUD: the bank feature's pending
//! amount (`+0x28`) is **replaced**, not added to (`0x4AC1BE`), and the
//! front end's sound `0x11` plays whether the feature exists or not
//! (`0x4AC1CB`, [`crate::fe_sounds::CASH_PICKUP`]). Each HUD update
//! (`0x4A9EF0`), while the bank shows, a pending amount becomes the text of
//! `Cash_Bank`, `"%s %$d"` (`0x790980`) of `HUD_GETAWAY_CASH` ("Bank
//! Reward:") and the amount, its `Cash_Animate` script restarted from 0
//! (`0x51CF70(.., 1)`, 2700 ms: in, a bounce, held, up and out), and the
//! pending cleared; while it is hidden the pending is kept for the first
//! visible update. A tip pays with neither (`0x532D40`). As the line's
//! script ends it sends the bank's figure its `Flash`, 300 ms.
//!
//! **Ours**: the object is drawn only while its script runs (the original
//! keeps it at alpha 0 after), and not the package's load-time pass of
//! `INIT`'s chain, which the original's loading screen hides.

/// `Cash_Bank` (`0x7984F8`) in `HUD_SingleRace.fng`.
pub const OBJECT: u32 = 0x192F_96D9;
/// `CASH_ANIMATE` (`0x790970`), and its length.
pub const SCRIPT: u32 = 0x6287_657C;
pub const SCRIPT_MS: f32 = 2700.0;
/// `FLASH`, `CASH_DATA`'s own, and its length.
pub const FLASH: u32 = 0x02C8_56ED;
pub const FLASH_MS: f32 = 300.0;
/// `HUD_GETAWAY_CASH` (`0x4A9F57`), English "Bank Reward:".
pub const LABEL: u32 = 0x5D10_F6AF;
/// `0x790980`.
pub const FORMAT: &str = "%s %$d";

/// The bank feature's pending amount and the line it shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CashHud {
    pending: u32,
    /// The text and the second its script started.
    shown: Option<(String, f32)>,
}

impl CashHud {
    /// `0x4AC1B0`: the pending amount replaced.
    pub fn collect(&mut self, amount: u32) {
        self.pending = amount;
    }

    /// `0x4A9EF0`: while the bank shows, a pending amount starts the line
    /// at `now` (seconds). Whether it started one.
    pub fn update(&mut self, visible: bool, now: f32, label: &str) -> bool {
        if !visible || self.pending == 0 {
            return false;
        }
        let text = format!("{label} {}", crate::feng::money(self.pending));
        self.shown = Some((text, now));
        self.pending = 0;
        true
    }

    /// The line's text and its script's time in ms while the script runs.
    pub fn change(&self, now: f32) -> Option<(&str, f32)> {
        let (text, start) = self.shown.as_ref()?;
        let ms = ((now - start) * 1000.0).max(0.0);
        (ms < SCRIPT_MS).then_some((text.as_str(), ms))
    }

    /// The bank's figure's [`FLASH`], ms into it: it starts as the line's
    /// script ends.
    pub fn flash(&self, now: f32) -> Option<f32> {
        let (_, start) = self.shown.as_ref()?;
        let ms = (now - start) * 1000.0 - SCRIPT_MS;
        (0.0..FLASH_MS).contains(&ms).then_some(ms)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LABEL_EN: &str = "Bank Reward:";

    /// A replace, not a sum; a hidden bank keeps the amount; the script
    /// runs 2.7 s and a new pickup restarts it.
    #[test]
    fn a_pickup_shows_its_amount_once_visible() {
        let mut hud = CashHud::default();
        hud.collect(500);
        hud.collect(300);
        assert!(hud.update(true, 1.0, LABEL_EN));
        assert_eq!(hud.change(1.0), Some(("Bank Reward: 300", 0.0)));
        assert!(!hud.update(true, 1.1, LABEL_EN));
        let mut hidden = CashHud::default();
        hidden.collect(500);
        for frame in 0..10 {
            assert!(!hidden.update(false, frame as f32, LABEL_EN));
            assert_eq!(hidden.change(frame as f32), None);
        }
        assert!(hidden.update(true, 20.0, LABEL_EN));
        assert_eq!(hidden.change(20.0), Some(("Bank Reward: 500", 0.0)));
        let (_, ms) = hidden.change(21.35).unwrap();
        assert!((ms - 1350.0).abs() < 0.5);
        assert_eq!(hidden.change(22.7), None);
        // The bank's figure flashes as the line ends.
        assert_eq!(hidden.flash(21.35), None);
        assert!((hidden.flash(22.8).unwrap() - 100.0).abs() < 0.5);
        assert_eq!(hidden.flash(23.1), None);
        // A second pickup while it runs: from 0 with the new text.
        hidden.collect(1_234_567);
        assert!(hidden.update(true, 21.5, LABEL_EN));
        assert_eq!(hidden.change(21.5), Some(("Bank Reward: 1,234,567", 0.0)));
    }

    /// The object, its script's length and the label in the game's data.
    #[test]
    fn the_line_is_the_packages() {
        let Ok(raw) = std::fs::read("../nfsu2/GLOBAL/InGameFreeRoam.bun") else {
            return;
        };
        let bundle = if raw.starts_with(b"JDLZ") {
            gizmo_nfs::compression::decompress(&raw).unwrap()
        } else {
            raw
        };
        let (_, body) = crate::feng::packages(&bundle)
            .into_iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("HUD_SingleRace.fng"))
            .unwrap();
        let package = crate::feng::Package::parse(&body);
        let object = package
            .objects
            .iter()
            .find(|object| object.hash == OBJECT)
            .expect("Cash_Bank");
        assert_eq!(
            object.script(SCRIPT).map(|script| script.length),
            Some(2700)
        );
        if let Ok(english) = std::fs::read("../nfsu2/LANGUAGES/English.bin") {
            let strings = crate::language::Strings::parse(&english);
            assert_eq!(strings.get(LABEL), Some(LABEL_EN));
        }
    }
}
