//! The Graphics shop's cart and what it costs (item 73;
//! `tools/research-run46-51/SHOPS2.md` 3.3,
//! `tools/research-decals-paint/READS.md` 4).
//!
//! **The original's**:
//! - **The cart** (`0x53AF20`, `0x54FDB0`): one node per car slot, a new
//!   word for a slot dropping its older node; a node with no part takes the
//!   slot's part off and costs nothing. The body paint (slot 63) is a node
//!   like the others.
//! - **The total** (`0x521530`): every node with a part at its price
//!   (`0x514280`), the layouts (slots 52 to 62) left out.
//! - **The checkout** (`0x547570`): every node with a part paid at that
//!   price, the layouts too, the bank held at 0; then the part's bit set in
//!   the car's owned block, except for slots 63 and 68 to 71 and 73 (the
//!   body paint and the engine, spoiler, brake, muffler and rim paints).
//! - **A pick's test** (`0x563410` a paint, `0x559240` a vinyl, `0x56B960`
//!   a decal): "not enough bank" when the part's price and the cart's total
//!   as it stands (a slot's older node still in it) are over the bank.
//! - **No ownership**: none of these asks whether the car owned the part
//!   before. The owned test (`0x521BE0`) is called only by the Body shop's,
//!   the rims', the trunk audio's and the neon's browsers (`0x566490`,
//!   `0x567A50`, `0x568D30`, `0x56A300`), and the price shown on a paint,
//!   vinyl or decal row is `0x514280`'s alone (`0x55D0D0`, `0x545510`,
//!   `0x546F40`), so a
//!   paint, vinyl or decal the car had before is charged again.
//! - **Purchase Setup** (`0x562B90`): with a cart, the question; with none,
//!   "Please make a selection to install before checking out!"; the bank is
//!   not tested.

/// A cart's word: a car slot and its part, `None` to take it off.
pub type Node = (u16, Option<u32>);

/// The body paint's car slot.
pub const PAINT_SLOT: u16 = 63;

/// A decal layout's slot (52 to 58, the wide body's 59 to 62), which the
/// total leaves out and the checkout charges.
pub fn is_layout(slot: u16) -> bool {
    (52..=62).contains(&slot)
}

/// The cart as the original holds it (`0x53AF20`): each slot's last word,
/// the parts alone.
pub fn parts(cart: &[Node]) -> Vec<(u16, u32)> {
    let mut seen = Vec::new();
    let mut out = Vec::new();
    for &(slot, part) in cart.iter().rev() {
        if seen.contains(&slot) {
            continue;
        }
        seen.push(slot);
        if let Some(part) = part {
            out.push((slot, part));
        }
    }
    out.reverse();
    out
}

/// `0x521530`: what the cart shows, `price(slot, part)` each part, the
/// layouts left out.
pub fn total(cart: &[Node], price: &dyn Fn(u16, u32) -> u32) -> u32 {
    parts(cart)
        .into_iter()
        .filter(|&(slot, _)| !is_layout(slot))
        .fold(0u32, |sum, (slot, part)| {
            sum.saturating_add(price(slot, part))
        })
}

/// `0x547570`: what the checkout takes, the layouts as well.
pub fn charge(cart: &[Node], price: &dyn Fn(u16, u32) -> u32) -> u32 {
    parts(cart).into_iter().fold(0u32, |sum, (slot, part)| {
        sum.saturating_add(price(slot, part))
    })
}

/// A pick's test (`0x563410`, `0x559240`, `0x56B960`): the part's price
/// and the cart's total within the bank.
pub fn affordable(price: u32, total: u32, bank: u32) -> bool {
    price.saturating_add(total) <= bank
}

/// Purchase Setup's dialog (`0x562B90`), by whether the cart holds a word:
/// the question, or the empty cart's notice. The bank is not tested: each
/// pick was, and what the layouts add is taken at the checkout, the bank
/// held at 0. Outside the career the original asks
/// `PAINT_SHOP_CONFIRM_INSTALL_SETUP` (`0x7F24787`) and charges nothing;
/// the port's free roam keeps a bank (`bank::DEV_BANK`, ours) and asks to
/// purchase.
pub fn purchase_setup(empty: bool) -> &'static str {
    if empty {
        "PAINT_SHOP_CANT_PURCHASE_NO_CHANGES"
    } else {
        "PAINT_SHOP_CONFIRM_PURCHASE_SETUP"
    }
}

/// `0x547570`'s switch: whether the checkout marks a slot's part owned.
pub fn marks_owned(slot: u16) -> bool {
    !matches!(slot, 63 | 68 | 69 | 70 | 71 | 73)
}

/// What BACK on the Graphics shop's first screen asks
/// (`UI_ChoosePaintCategory`, `0x562C50` on PAD_BACK).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leaving {
    /// In the career (`0x850078` 1), cart or none, from the door or not:
    /// `SHOP_EXIT_CONFIRMATION`, Yes `0x51123592` ([`exit_yes`]), No and
    /// BACK `0x34DC1BCF`, the screen kept (`0x538CA0`).
    Exit,
    /// Outside it with a cart (Customize): on `GenericDialog_SMALL`,
    /// `PAINT_SHOP_CONFIRM_INSTALL_CHANGED_SETUP`, Yes `0x51A33F36` the
    /// cart fitted (`0x547570`), No `0x562F5DAC` the car put back
    /// (`0x4D8EC0`), both then out; BACK `0x34DC1BCF` kept.
    Install,
    /// Outside it with no cart: out with no question (the screen's script).
    Out,
}

/// BACK on the Graphics shop's first screen ([`Leaving`]).
pub fn leaving(career: bool, cart_empty: bool) -> Leaving {
    if career {
        Leaving::Exit
    } else if cart_empty {
        Leaving::Out
    } else {
        Leaving::Install
    }
}

/// The exit question's Yes (`0x562C50` on `0x51123592`): with the cart
/// empty (`0x8389C8` its own head) out, `None`; with a cart, on
/// `GenericDialog_SMALL`, `PAINT_SHOP_CONFIRM_PURCHASE_CHANGED_SETUP`, Yes
/// `0x51A33F36` the cart bought, No `0x562F5DAC` the car put back, both
/// then out, BACK `0x34DC1BCF` the screen kept.
pub fn exit_yes(cart_empty: bool) -> Option<&'static str> {
    (!cart_empty).then_some("PAINT_SHOP_CONFIRM_PURCHASE_CHANGED_SETUP")
}

/// [`Leaving::Install`]'s question.
pub const INSTALL_CHANGED_SETUP: &str = "PAINT_SHOP_CONFIRM_INSTALL_CHANGED_SETUP";

/// A Graphics shop row that Cancel Changes clears (`0x562C50` on
/// `PAD_BUTTON1`, the help bar's Cancel Changes; Purchase Setup, the
/// fourth row by `0x51F820`'s count from 1, asks nothing).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Paint,
    Vinyls,
    Decals,
}

impl Category {
    /// The question, by the row's `+0x48`: 0 the vinyls', 1 the decals',
    /// any other the paint's; Yes `0xE75749D4`, No `0x34DC1BCF`, BACK
    /// `0xB4EDEB6D`, the last two only closing it.
    pub fn question(self) -> &'static str {
        match self {
            Category::Vinyls => "CONFIRM_RESET_CUSTOMIZE_CATEGORY_VINYLS",
            Category::Decals => "CONFIRM_RESET_CUSTOMIZE_CATEGORY_DECALS",
            Category::Paint => "CONFIRM_RESET_CUSTOMIZE_CATEGORY_PAINT",
        }
    }

    /// Whether the Yes drops a cart word for `slot` (`0x561A40`): the
    /// vinyls' four layers and each layer's colours (`0x547540`, by
    /// `0x53B0E0` and `0x50EDE0`: slots 64 to 67, 77 to 92); the decals and
    /// their layouts (`0x530240`: 97 to 152, 52 to 62); the body paint and
    /// the paints of slots 68 to 74 (the roof's 75 and the mirrors' 76
    /// kept, as the original keeps them). The car then shows the cart left
    /// (`0x55C460`).
    pub fn drops(self, slot: u16) -> bool {
        match self {
            Category::Vinyls => (64..=67).contains(&slot) || (77..=92).contains(&slot),
            Category::Decals => (97..=152).contains(&slot) || (52..=62).contains(&slot),
            Category::Paint => slot == PAINT_SLOT || (68..=74).contains(&slot),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Prices by slot, as `0x514280` would give them: the paint $200, a
    /// vinyl $300, a decal $25, a layout $25.
    fn price(slot: u16, _: u32) -> u32 {
        match slot {
            PAINT_SLOT => 200,
            64..=67 => 300,
            52..=62 => 25,
            97..=152 => 25,
            _ => 0,
        }
    }

    /// `0x53AF20`: a slot's last word stands; a removal costs nothing.
    #[test]
    fn a_slot_keeps_its_last_word() {
        let cart = [
            (64, Some(1)),
            (PAINT_SLOT, Some(7)),
            (64, Some(2)),
            (97, Some(3)),
            (97, None),
        ];
        assert_eq!(parts(&cart), vec![(PAINT_SLOT, 7), (64, 2)]);
        assert_eq!(total(&cart, &price), 500);
        assert_eq!(charge(&cart, &price), 500);
    }

    /// `0x521530` leaves the layouts out; `0x547570` charges them.
    #[test]
    fn the_checkout_charges_the_layouts_the_total_leaves_out() {
        let cart = [(57, Some(9)), (137, Some(4)), (138, Some(5))];
        assert_eq!(total(&cart, &price), 50);
        assert_eq!(charge(&cart, &price), 75);
    }

    /// No ownership enters: the paint the car wore before, picked again,
    /// is in the total at its price (a red, a blue, the red again: $200).
    #[test]
    fn a_part_had_before_costs_again() {
        let cart = [
            (PAINT_SLOT, Some(1)),
            (PAINT_SLOT, Some(2)),
            (PAINT_SLOT, Some(1)),
        ];
        assert_eq!(total(&cart, &price), 200);
    }

    /// The pick's test: within the bank to the dollar.
    #[test]
    fn a_pick_fits_the_bank_with_the_cart() {
        assert!(affordable(300, 200, 500));
        assert!(!affordable(300, 201, 500));
    }

    /// `0x562B90`: `0xA0C16CAB` with a cart, `0x51E3F647` without, no
    /// bank in it.
    #[test]
    fn purchase_setup_asks_without_the_bank() {
        let hash = |s: &str| {
            s.bytes().fold(0xFFFF_FFFFu32, |h, b| {
                h.wrapping_mul(33).wrapping_add(u32::from(b))
            })
        };
        assert_eq!(hash(purchase_setup(false)), 0xA0C1_6CAB);
        assert_eq!(hash(purchase_setup(true)), 0x51E3_F647);
    }

    /// `0x562C50` on PAD_BACK: the career asks to leave whatever the cart
    /// (`cmp [0x850078], 1` before the question pushing `0xD76E0B5A`, Yes
    /// `0x51123592`); outside it a cart asks `0x511CCA10` (Yes
    /// `0x51A33F36`, No `0x562F5DAC`, BACK `0x34DC1BCF`); that Yes with a
    /// cart asks `0xA6C0D334` with the same three.
    #[test]
    fn leaving_the_graphics_shop_asks_as_the_original() {
        let hash = |s: &str| {
            s.bytes().fold(0xFFFF_FFFFu32, |h, b| {
                h.wrapping_mul(33).wrapping_add(u32::from(b))
            })
        };
        assert_eq!(leaving(true, true), Leaving::Exit);
        assert_eq!(leaving(true, false), Leaving::Exit);
        assert_eq!(leaving(false, false), Leaving::Install);
        assert_eq!(leaving(false, true), Leaving::Out);
        assert_eq!(exit_yes(true), None);
        assert_eq!(hash(exit_yes(false).unwrap()), 0xA6C0_D334);
        assert_eq!(hash(INSTALL_CHANGED_SETUP), 0x511C_CA10);
    }

    /// `0x562C50` on PAD_BUTTON1: not on the fourth row (`cmp eax, 4`
    /// after `0x495910`), the text by the row's category, Yes `0xE75749D4`
    /// into `0x561A40`, whose three cases clear the slots `drops` names.
    #[test]
    fn cancel_changes_clears_one_category() {
        let hash = |s: &str| {
            s.bytes().fold(0xFFFF_FFFFu32, |h, b| {
                h.wrapping_mul(33).wrapping_add(u32::from(b))
            })
        };
        assert_eq!(hash(Category::Vinyls.question()), 0x6EE6_4972);
        assert_eq!(hash(Category::Decals.question()), 0x449A_9DD9);
        assert_eq!(hash(Category::Paint.question()), 0x1A31_1489);
        assert!(Category::Vinyls.drops(64) && Category::Vinyls.drops(92));
        assert!(!Category::Vinyls.drops(93) && !Category::Vinyls.drops(PAINT_SLOT));
        assert!(Category::Decals.drops(52) && Category::Decals.drops(152));
        assert!(!Category::Decals.drops(63) && !Category::Decals.drops(96));
        assert!(Category::Paint.drops(PAINT_SLOT) && Category::Paint.drops(74));
        assert!(!Category::Paint.drops(75) && !Category::Paint.drops(76));
    }

    /// `0x547570` marks every part owned but the body and component paints'.
    #[test]
    fn the_paints_are_never_owned() {
        for slot in [63, 68, 69, 70, 71, 73] {
            assert!(!marks_owned(slot), "{slot}");
        }
        for slot in [52, 64, 72, 74, 75, 76, 97] {
            assert!(marks_owned(slot), "{slot}");
        }
    }
}
