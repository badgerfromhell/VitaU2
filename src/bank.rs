//! The player's bank and what the shops charge against it
//! (`tools/research-run46-51/SHOPS2.md` 3.2 and 4.1). The career's bank is
//! `0x861E74`; buying takes a part's price from it, held at 0, and marks the
//! part owned on the car (`0x5289F0`, `0x503D50`), so fitting it again later
//! is free. A stock part, a level-4 (unique) part and one the car owns cost
//! nothing.
//!
//! Free roam has no career to fill the bank, so a new save starts with
//! [`DEV_BANK`] (a design call of 2026-09-27: a generous amount for
//! development, to be set for canon later); the save keeps it, and editing the
//! save's `bank=` line tops it off.

/// A new save's bank (ours, for development): the most the shops' `$`
/// field shows, nine digits.
pub const DEV_BANK: u32 = 999_999_999;

/// What a shop says to a part picked (`0x566490`'s checks, in its order).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// `CUSTOMIZE_CONFIRM_PART_ALREADY_INSTALLED`.
    AlreadyInstalled,
    /// `CUSTOMIZE_NOT_ENOUGH_MONEY`.
    NotEnough { price: u32 },
    /// `CUSTOMIZE_CONFIRM_PURCHASE_PART`: a yes pays, owns and installs.
    Buy { price: u32 },
    /// `CUSTOMIZE_CONFIRM_APPLY_PART`: owned, stock or free.
    Install,
}

/// The verdict on one part: fitted already, owned, its price, the bank.
pub fn verdict(fitted: bool, owned: bool, price: u32, bank: u32) -> Verdict {
    if fitted {
        Verdict::AlreadyInstalled
    } else if owned || price == 0 {
        Verdict::Install
    } else if bank < price {
        Verdict::NotEnough { price }
    } else {
        Verdict::Buy { price }
    }
}

/// A package's cost (`0x5415E0`): the prices of its parts the car neither has
/// fitted nor owns (`0x540FE0`), less `discount` percent, integer division,
/// when there are two or more of them (`0x541040`); and the saving, `None`
/// where the discount does not apply (`DISCOUNT_NOT_APPLICABLE`).
pub fn package_cost(prices: &[u32], discount: u32) -> (u32, Option<u32>) {
    let sum: u32 = prices.iter().sum();
    if prices.len() > 1 {
        let cost = sum * (100 - discount.min(100)) / 100;
        (cost, Some(sum - cost))
    } else {
        (sum, None)
    }
}

/// Megalow Parts, by its shop record's `+0x38`, `bStringHash("CC_MEGALOW")`.
pub const MEGALOW: u32 = 0x7FC8_D0D0;

/// The package discount at the shop whose record's `+0x38` is `shop`, in
/// percent (`0x5415E0`): a package of two parts or more costs 80/100 of
/// their sum at Megalow Parts and 90/100 at every other shop, and outside a
/// shop.
pub fn package_discount(shop: Option<u32>) -> u32 {
    if shop == Some(MEGALOW) {
        20
    } else {
        10
    }
}

/// The package screen's discount label (`0x5623F5..0x562440`):
/// `DISCOUNT_MEGALOW_TITLE` at Megalow Parts, `DISCOUNT_GENERIC_TITLE`
/// elsewhere, each fetched with the default string where a file lacks it
/// (`0x4FFA80` at `0x56241B` and `0x562431`; `language::Strings::resolve`).
/// The strings are printf formats, "20%% Discount:" (`0x537B80`):
/// [`printf_text`] reads them.
pub fn discount_label(shop: Option<u32>) -> &'static str {
    if shop == Some(MEGALOW) {
        "DISCOUNT_MEGALOW_TITLE"
    } else {
        "DISCOUNT_GENERIC_TITLE"
    }
}

/// What a discount or total of 0 reads (`0x562461`, `0x562496`):
/// `DISCOUNT_NOT_APPLICABLE` through `0x4FFA80`, the default string where
/// a file lacks it.
pub const NOT_APPLICABLE: &str = "DISCOUNT_NOT_APPLICABLE";

/// A printf format with no arguments as it prints: `%%` is `%`.
pub fn printf_text(format: &str) -> String {
    format.replace("%%", "%")
}

/// The package screen's discount and total as `0x5623D8` prints them: the
/// amount `%$d` when over 0, else "n/a" (`DISCOUNT_NOT_APPLICABLE`, which
/// `n_a` stands for).
pub fn amount_or(amount: u32, money: &dyn Fn(u32) -> String, n_a: &str) -> String {
    if amount > 0 {
        money(amount)
    } else {
        n_a.to_string()
    }
}

/// The bank after paying `price`, held at 0 as `0x5289F0` holds it.
pub fn pay(bank: u32, price: u32) -> u32 {
    bank.saturating_sub(price)
}

/// The car's Total Spent On Car (its record's `+0x7F0`, the status
/// screen's row) after a purchase that charged `price`: a body part, a rim,
/// a specialty or a conversion (`0x5289F0`), a performance part
/// (`0x521B00`), the Graphics shop's cart item by item (`0x547570`). The
/// sum is not held at the bank's floor: it counts the price, not what the
/// bank had.
pub fn spent_on_purchase(spent: u32, price: u32) -> u32 {
    spent.wrapping_add(price)
}

/// What a performance package adds to the car's Total Spent On Car
/// (`0x54FE50`): each of its parts the car did not own before at its own
/// price (`0x530350` skips an owned one), not the package's discounted
/// cost, which is the bank's (`package_cost`).
pub fn package_spent(parts: &[(u32, bool)]) -> u32 {
    parts
        .iter()
        .filter(|&&(_, owned)| !owned)
        .fold(0u32, |sum, &(price, _)| sum.wrapping_add(price))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `0x566490`'s order: fitted first, then owned or free, then the bank.
    #[test]
    fn a_pick_is_judged_in_the_originals_order() {
        assert_eq!(verdict(true, false, 300, 0), Verdict::AlreadyInstalled);
        assert_eq!(verdict(false, true, 300, 0), Verdict::Install);
        assert_eq!(verdict(false, false, 0, 0), Verdict::Install);
        assert_eq!(
            verdict(false, false, 300, 299),
            Verdict::NotEnough { price: 300 }
        );
        assert_eq!(verdict(false, false, 300, 300), Verdict::Buy { price: 300 });
        assert_eq!(pay(250, 300), 0);
        assert_eq!(pay(DEV_BANK, 1000), 999_998_999);
    }

    /// Total Spent On Car: a part at the price charged, even past what the
    /// bank held; a package at its new parts' own prices, the owned ones
    /// left out, while the bank pays the discounted cost.
    #[test]
    fn what_a_purchase_adds_to_the_cars_spent() {
        assert_eq!(spent_on_purchase(1_000, 300), 1_300);
        assert_eq!(pay(250, 300), 0);
        assert_eq!(spent_on_purchase(0, 300), 300);
        let parts = [(900, false), (1200, true), (700, false)];
        assert_eq!(package_spent(&parts), 1_600);
        assert_eq!(package_cost(&[900, 700], 10), (1_440, Some(160)));
        assert_eq!(package_spent(&[(900, true)]), 0);
    }

    /// SHOPS2.md 4.1: 10% off two parts or more, integer division; one part
    /// at its price with the discount not applicable.
    #[test]
    fn a_package_takes_its_discount() {
        assert_eq!(package_cost(&[900, 1200, 700], 10), (2520, Some(280)));
        assert_eq!(package_cost(&[899, 1], 20), (720, Some(180)));
        assert_eq!(package_cost(&[1200], 10), (1200, None));
        assert_eq!(package_cost(&[], 10), (0, None));
    }

    /// `0x5415E0` and `0x5623D8`: Megalow Parts takes 20% off and says so,
    /// every other shop 10%; the PC's Street transmission at Megalow, its
    /// shift kit installed, is "20% Discount: 180" and "Total Cost: 720"
    /// for the flywheel and the differential (`research-run98/screens/4`).
    #[test]
    fn megalow_takes_twenty_percent() {
        assert_eq!(MEGALOW, crate::car_parts_db::bstring_hash("CC_MEGALOW"));
        let megalow = Some(MEGALOW);
        assert_eq!(package_discount(megalow), 20);
        assert_eq!(package_discount(Some(0x1234)), 10);
        assert_eq!(package_discount(None), 10);
        assert_eq!(
            package_cost(&[400, 500], package_discount(megalow)),
            (720, Some(180))
        );
        assert_eq!(
            package_cost(&[400, 500], package_discount(None)),
            (810, Some(90))
        );
        assert_eq!(discount_label(megalow), "DISCOUNT_MEGALOW_TITLE");
        assert_eq!(printf_text("20%% Discount:"), "20% Discount:");
        let money = |amount: u32| format!("{amount}");
        assert_eq!(amount_or(180, &money, "n/a"), "180");
        assert_eq!(amount_or(0, &money, "n/a"), "n/a");
    }
}
