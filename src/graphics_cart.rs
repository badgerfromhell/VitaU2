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
//!   paint, vinyl or decal the car had before, and has no more, is charged
//!   again. One it has on now is not ([`prune`]), a paint aside.
//! - **What changes nothing** ([`prune`]: `0x53B420` the vinyls, `0x530160`
//!   the decals and layouts): the words that equal the car as it was bought
//!   (`0x838980+0x940`) go as the shop's first page opens (`0x5571B0`,
//!   before its total) and first at the checkout, so its total, the exit
//!   and Purchase Setup see a cart that changes nothing as an empty one.
//! - **A unique vinyl** (`NUMCOLOURS` 0x40) stands alone: a word of either
//!   kind drops the other's ([`add_vinyl`], `0x54FDB0`), and any vinyl word
//!   over a unique on the car clears the four layers first (`0x55C460` the
//!   car shown, `0x547570` the checkout). The port keeps that clearing in
//!   the cart, as the other layers' words with no part, so what reads the
//!   cart needs no rule of its own.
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

/// The vinyl layers' car slots, bottom to top.
pub const LAYERS: [u16; 4] = [64, 65, 66, 67];

fn is_layer(slot: u16) -> bool {
    LAYERS.contains(&slot)
}

/// Whether `slot` is one of `layer`'s four colours (`0x50EDE0`): 77 to 80
/// the bottom layer's, on to 92.
fn is_colour_of(layer: u16, slot: u16) -> bool {
    is_layer(layer) && (77 + 4 * (layer - 64)..81 + 4 * (layer - 64)).contains(&slot)
}

fn is_decal(slot: u16) -> bool {
    (97..=152).contains(&slot)
}

/// The car as it was bought (`0x838980+0x940`), as the cart's rules ask of
/// it.
pub struct Car<'a> {
    /// Its part in a car slot, the stock one where it has none of its own
    /// (a decal zone's layout, a layer's colour).
    pub own: &'a dyn Fn(u16) -> Option<u32>,
    /// Whether a vinyl is a unique, its `NUMCOLOURS` 0x40.
    pub unique: &'a dyn Fn(u32) -> bool,
}

impl Car<'_> {
    fn unique_in(&self, layer: u16) -> bool {
        (self.own)(layer).is_some_and(|hash| (self.unique)(hash))
    }

    /// Whether the car has a unique vinyl on.
    pub fn unique_on(&self) -> bool {
        LAYERS.iter().any(|&layer| self.unique_in(layer))
    }

    /// The car's vinyl a word on `layer` is held against (`0x50EFD0`): the
    /// layer's own; with a unique on, the first vinyl of the first three
    /// layers whichever is asked for (a unique on the fourth alone is only
    /// that layer's).
    pub fn vinyl(&self, layer: u16) -> Option<u32> {
        self.unique_on()
            .then(|| LAYERS[..3].iter().find_map(|&each| (self.own)(each)))
            .flatten()
            .or_else(|| (self.own)(layer))
    }
}

/// The cart's word on a slot, `Some(None)` its part taken off.
fn word(cart: &[Node], slot: u16) -> Option<Option<u32>> {
    cart.iter()
        .rev()
        .find(|&&(each, _)| each == slot)
        .map(|&(_, part)| part)
}

/// What the car holds in `slot` with the cart on.
fn shown(cart: &[Node], car: &Car, slot: u16) -> Option<u32> {
    word(cart, slot).unwrap_or_else(|| (car.own)(slot))
}

/// `0x521580`: whether a unique vinyl is in the cart.
fn holds_unique(cart: &[Node], car: &Car) -> bool {
    cart.iter()
        .any(|&(slot, part)| is_layer(slot) && part.is_some_and(|hash| (car.unique)(hash)))
}

/// `0x53B0E0`: a layer's word and its colours' out of the cart.
fn drop_layer(cart: &mut Vec<Node>, layer: u16) {
    cart.retain(|&(slot, _)| slot != layer && !is_colour_of(layer, slot));
}

/// The four layers cleared before a vinyl goes on: every layer with no word
/// in the cart is given one that empties it.
fn clear_rest(cart: &mut Vec<Node>) {
    for layer in LAYERS {
        if word(cart, layer).is_none() {
            cart.push((layer, None));
        }
    }
}

/// A paint, a vinyl's colour, a decal or a layout into the cart, its slot's
/// older word dropped (`0x53AF20`, `0x5474D0`); `None` takes the slot's part
/// off, a word only where the car has one (`0x530290`).
pub fn put(cart: &mut Vec<Node>, car: &Car, slot: u16, part: Option<u32>) {
    cart.retain(|&(each, _)| each != slot);
    if part.is_some() || (car.own)(slot).is_some() {
        cart.push((slot, part));
    }
}

/// `0x54FDB0`: a vinyl into the cart on `layer`. The layer's older word goes
/// with its colours; where the new vinyl or one in the cart is a unique,
/// every layer's do. Over a unique on the car the other layers are cleared
/// (`0x55C460`, `0x547570`).
///
/// A unique put over the car's own ordinary vinyls clears them too, as its
/// question says ("All other vinyls that are currently installed will be
/// removed") and as the browser shows it (`0x55C370`). That one is ours: the
/// original's checkout looks for a unique on the car alone, and leaves them
/// on under or over it.
pub fn add_vinyl(cart: &mut Vec<Node>, car: &Car, layer: u16, hash: u32) {
    let unique = (car.unique)(hash);
    if unique || holds_unique(cart, car) {
        LAYERS.iter().for_each(|&each| drop_layer(cart, each));
    } else {
        drop_layer(cart, layer);
    }
    cart.push((layer, Some(hash)));
    if unique || car.unique_on() {
        clear_rest(cart);
    }
}

/// `0x5477F0`: the Remove of a layer's question. The layer's word and its
/// colours go, and one that empties it comes where the car has a vinyl
/// there. With a unique on the car or in the cart every layer's words go,
/// and the layer emptied is the car's unique's.
pub fn remove_vinyl(cart: &mut Vec<Node>, car: &Car, layer: u16) {
    let mut layer = layer;
    if car.unique_on() || holds_unique(cart, car) {
        LAYERS.iter().for_each(|&each| drop_layer(cart, each));
        if let Some(&own) = LAYERS.iter().rev().find(|&&each| car.unique_in(each)) {
            layer = own;
        }
    } else {
        drop_layer(cart, layer);
    }
    if (car.own)(layer).is_some() {
        cart.push((layer, None));
        if car.unique_on() {
            clear_rest(cart);
        }
    }
}

/// The vinyl whose colours the layers' Repaint opens on `layer`
/// (`0x56AC51..0x56ACD2`, the button named by `0x5535D0`), where it has any
/// to change: the one it shows, and none with a unique in the cart or on the
/// car. The original takes the car's own on a layer the cart empties; the
/// colours of a vinyl taken off show nowhere, so not here (ours).
pub fn repainted(cart: &[Node], car: &Car, layer: u16) -> Option<u32> {
    if holds_unique(cart, car) || car.unique_on() {
        return None;
    }
    shown(cart, car, layer)
}

/// Reorder Layers (`0x563290`, `0x561AD0`): the vinyls of two layers change
/// places in the cart, each with the colours it shows; `false`, and nothing
/// moved, where `from` shows none, or with a unique in the cart or on the
/// car (on it still where the cart takes it off).
pub fn reorder(cart: &mut Vec<Node>, car: &Car, from: u16, to: u16) -> bool {
    if car.unique_on() || holds_unique(cart, car) || shown(cart, car, from).is_none() {
        return false;
    }
    let gather = |layer: u16| {
        let first = 77 + 4 * (layer - 64);
        (
            shown(cart, car, layer),
            [0, 1, 2, 3].map(|n| shown(cart, car, first + n)),
        )
    };
    let moved = [(to, gather(from)), (from, gather(to))];
    drop_layer(cart, from);
    drop_layer(cart, to);
    for (layer, (part, colours)) in moved {
        cart.push((layer, part));
        // An empty layer has no colours to bring (`0x5216C0`).
        let first = 77 + 4 * (layer - 64);
        cart.extend(
            (first..)
                .zip(colours)
                .filter(|(_, colour)| part.is_some() && colour.is_some()),
        );
    }
    true
}

/// Whether the vinyl under the browser's cursor is shown on its layer alone
/// (`0x55C370`): it is a unique, or one is on the car or in the cart.
pub fn browsed_alone(cart: &[Node], car: &Car, hash: u32) -> bool {
    (car.unique)(hash)
        || LAYERS
            .iter()
            .any(|&layer| shown(cart, car, layer).is_some_and(|hash| (car.unique)(hash)))
}

/// The cart's words that change nothing, dropped: run as the shop's first
/// page opens (`0x5571B0`) and first at the checkout (`0x547570`).
///
/// - **The vinyls** (`0x53B420`): a layer's word that is the car's own there
///   ([`Car::vinyl`]) goes with its colours', unless it is a vinyl and one
///   of those colours is not the car's. A colour whose layer has no word
///   stays, whatever it is.
/// - **The decals and layouts** (`0x530160`): a word that is the car's own
///   goes, but a layout's stays while the cart holds any word on its zone's
///   first decal: the hood's (52) on 97, the left quarter's (57, 61) on 137,
///   the right's (58, 62) on 145. The original starts over after each it
///   drops, so a layout is judged by the decals left.
/// - The paints are never dropped.
pub fn prune(cart: &mut Vec<Node>, car: &Car) {
    // One word a slot, its last (`0x53AF20`).
    for at in (0..cart.len()).rev() {
        if cart[at + 1..].iter().any(|&(slot, _)| slot == cart[at].0) {
            cart.remove(at);
        }
    }
    let mut dropped = false;
    for layer in LAYERS {
        let Some(part) = word(cart, layer).filter(|&part| part == car.vinyl(layer)) else {
            continue;
        };
        let recoloured = cart
            .iter()
            .any(|&(slot, colour)| is_colour_of(layer, slot) && colour != (car.own)(slot));
        if part.is_none() || !recoloured {
            drop_layer(cart, layer);
            dropped |= part.is_some();
        }
    }
    // The words that stand for the clearing over the car's unique: gone
    // with the vinyl that asked for it, whole while another does.
    if car.unique_on() {
        let vinyls = |cart: &[Node], some: bool| {
            cart.iter()
                .any(|&(slot, part)| is_layer(slot) && (part.is_some() || !some))
        };
        if dropped && !vinyls(cart, true) {
            cart.retain(|&(slot, _)| !is_layer(slot));
        } else if vinyls(cart, false) {
            clear_rest(cart);
        }
    }
    cart.retain(|&(slot, part)| !is_decal(slot) || part != (car.own)(slot));
    let decals = [97, 137, 145].map(|slot| word(cart, slot).is_some());
    cart.retain(|&(slot, part)| {
        let kept = match slot {
            52 => decals[0],
            57 | 61 => decals[1],
            58 | 62 => decals[2],
            _ => false,
        };
        !is_layout(slot) || part != (car.own)(slot) || (part.is_some() && kept)
    });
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

    /// Repaint's vinyl: the layer's shown, none by a unique's side.
    #[test]
    fn repaint_takes_the_layer_s_vinyl() {
        let own = |slot: u16| (slot == 64).then_some(5);
        let unique = |hash: u32| hash == 9;
        let car = Car {
            own: &own,
            unique: &unique,
        };
        assert_eq!(repainted(&[], &car, 64), Some(5));
        assert_eq!(repainted(&[], &car, 65), None);
        assert_eq!(repainted(&[(65, Some(6))], &car, 65), Some(6));
        assert_eq!(repainted(&[(64, None)], &car, 64), None);
        // In the cart on any layer, or on the car under a word.
        assert_eq!(repainted(&[(66, Some(9))], &car, 64), None);
        let wears = |slot: u16| (slot == 65).then_some(9);
        let car = Car { own: &wears, ..car };
        assert_eq!(repainted(&[(65, None), (64, Some(5))], &car, 64), None);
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
    /// is in the total at its price (a red, a blue, the red again: $200),
    /// and so is a vinyl owned but not on the car now.
    #[test]
    fn a_part_had_before_costs_again() {
        let cart = [
            (PAINT_SLOT, Some(1)),
            (PAINT_SLOT, Some(2)),
            (PAINT_SLOT, Some(1)),
        ];
        assert_eq!(total(&cart, &price), 200);
        assert_eq!(pruned(&[(64, 2)], &[(64, Some(1))]), [(64, Some(1))]);
    }

    /// The car the rules below are tried against, by its parts: vinyls from
    /// 1000 are uniques, and an empty layer's colours are the stock ones,
    /// 900 and the slot's place in its layer.
    fn with_car<R>(own: &[(u16, u32)], act: impl FnOnce(&Car) -> R) -> R {
        let part = |slot: u16| {
            own.iter()
                .find(|&&(each, _)| each == slot)
                .map(|&(_, hash)| hash)
                .or_else(|| {
                    (77..=92)
                        .contains(&slot)
                        .then(|| 900 + u32::from((slot - 77) % 4))
                })
        };
        act(&Car {
            own: &part,
            unique: &|hash| (1000..2000).contains(&hash),
        })
    }

    /// `cart` pruned against the car.
    fn pruned(own: &[(u16, u32)], cart: &[Node]) -> Vec<Node> {
        with_car(own, |car| {
            let mut cart = cart.to_vec();
            prune(&mut cart, car);
            cart
        })
    }

    /// `0x53B420`: the vinyl the car wears, picked again, goes, with colours
    /// that are the car's; so does an empty layer's removal. Another vinyl,
    /// another layer's or a removal that takes one off stays.
    #[test]
    fn a_vinyl_the_car_wears_is_not_charged() {
        let own = [(64, 1), (77, 11), (78, 12)];
        assert_eq!(pruned(&own, &[(64, Some(1))]), []);
        let cart = [
            (64, Some(1)),
            (77, Some(11)),
            (78, Some(12)),
            (79, Some(902)),
        ];
        assert_eq!(pruned(&own, &cart), [], "a colour left stock is the car's");
        assert_eq!(pruned(&own, &[(66, None)]), []);
        for kept in [(64, Some(2)), (65, Some(1)), (64, None)] {
            assert_eq!(pruned(&own, &[kept]), [kept]);
        }
        // Going A, B and back to A: B's word and colours go as A comes.
        with_car(&own, |car| {
            let mut cart = Vec::new();
            add_vinyl(&mut cart, car, 64, 2);
            put(&mut cart, car, 77, Some(30));
            add_vinyl(&mut cart, car, 64, 1);
            assert_eq!(cart, [(64, Some(1))]);
            prune(&mut cart, car);
            assert_eq!(cart, []);
        });
    }

    /// `0x53B420`'s exception: the car's vinyl in another colour is a
    /// change, and pays for the vinyl again. A colour whose layer has no
    /// word is not looked at, the car's own or not.
    #[test]
    fn the_cars_vinyl_in_another_colour_stays() {
        let own = [(64, 1), (77, 11)];
        let cart = [(64, Some(1)), (77, Some(12))];
        assert_eq!(pruned(&own, &cart), cart);
        assert_eq!(total(&pruned(&own, &cart), &price), 300);
        // Another layer's colour does not hold it.
        let cart = [(64, Some(1)), (81, Some(12))];
        assert_eq!(pruned(&own, &cart), [(81, Some(12))]);
        let alone = [(77, Some(11))];
        assert_eq!(pruned(&own, &alone), alone);
    }

    /// `0x50EFD0`: with a unique on the car, that unique is the car's vinyl
    /// on every layer, so picked on another it goes too, and with it the
    /// words that cleared the other layers. On the fourth layer alone it is
    /// that layer's only.
    #[test]
    fn the_cars_unique_is_its_own_on_any_layer() {
        for (own, layer, stays) in [
            (65, 65, false),
            (65, 64, false),
            (65, 67, false),
            (67, 67, false),
            (67, 64, true),
        ] {
            with_car(&[(own, 1000)], |car| {
                let mut cart = Vec::new();
                add_vinyl(&mut cart, car, layer, 1000);
                let filled = cart.clone();
                prune(&mut cart, car);
                if stays {
                    assert_eq!(parts(&cart), parts(&filled), "{own} {layer}");
                } else {
                    assert_eq!(cart, [], "{own} {layer}");
                }
            });
        }
        // Another vinyl over it is a change, and so is taking it off.
        with_car(&[(65, 1000)], |car| {
            let mut cart = Vec::new();
            add_vinyl(&mut cart, car, 64, 1);
            prune(&mut cart, car);
            assert_eq!(on_layers(&cart, car), [Some(1), None, None, None]);
            remove_vinyl(&mut cart, car, 64);
            prune(&mut cart, car);
            assert_eq!(on_layers(&cart, car), [None; 4]);
            assert!(!cart.is_empty());
        });
    }

    /// `0x530160`: a decal or a layout the car has goes, an empty position's
    /// removal too; another, or one taken off, stays.
    #[test]
    fn a_decal_the_car_has_is_not_charged() {
        let own = [(53, 40), (105, 5), (152, 6)];
        assert_eq!(pruned(&own, &[(105, Some(5)), (152, Some(6))]), []);
        assert_eq!(pruned(&own, &[(97, None), (53, Some(40))]), []);
        let cart = [(105, Some(7)), (152, None), (53, Some(41))];
        assert_eq!(pruned(&own, &cart), cart);
    }

    /// `0x530160`'s exception: the hood's and the quarters' layouts the car
    /// has stay while the cart holds a word on their zone's first decal, a
    /// removal's as well, and the checkout charges them. Judged by the
    /// decals left, whichever word came first.
    #[test]
    fn a_layout_stays_with_its_zones_first_decal() {
        for (layout, first) in [(52, 97), (57, 137), (61, 137), (58, 145), (62, 145)] {
            let own = [(layout, 40), (first, 5), (first + 1, 6)];
            for word in [Some(7), None] {
                let cart = [(layout, Some(40)), (first, word)];
                assert_eq!(pruned(&own, &cart), cart, "{layout}");
                assert_eq!(total(&cart, &price) + 25, charge(&cart, &price));
            }
            // Its second decal does not hold it, nor a first the car has.
            let cart = [(layout, Some(40)), (first + 1, Some(7))];
            assert_eq!(pruned(&own, &cart), cart[1..], "{layout}");
            let cart = [(layout, Some(40)), (first, Some(5))];
            assert_eq!(pruned(&own, &cart), [], "{layout}");
        }
        // The other zones' layouts have no such decal.
        for (layout, first) in [(53, 105), (54, 113), (55, 121), (56, 129), (59, 121)] {
            let cart = [(layout, Some(40)), (first, Some(7))];
            assert_eq!(pruned(&[(layout, 40)], &cart), cart[1..], "{layout}");
        }
    }

    /// The paints are never dropped: the car's own, picked again, is
    /// charged (`0x53B420` and `0x530160` look at no other slot).
    #[test]
    fn a_paint_the_car_wears_is_still_charged() {
        let own = [(PAINT_SLOT, 1), (68, 2), (76, 3)];
        let cart = [(PAINT_SLOT, Some(1)), (68, Some(2)), (76, Some(3))];
        assert_eq!(pruned(&own, &cart), cart);
        assert_eq!(total(&pruned(&own, &cart), &price), 200);
    }

    /// Two layers' vinyls swapped and swapped back change nothing; swapped
    /// once, both are charged. A layer that shows none is not moved.
    #[test]
    fn layers_put_back_are_not_charged() {
        let own = [(64, 1), (77, 11), (66, 2), (85, 21)];
        with_car(&own, |car| {
            let mut cart = Vec::new();
            assert!(!reorder(&mut cart, car, 65, 64) && cart.is_empty());
            assert!(reorder(&mut cart, car, 64, 65));
            assert_eq!(on_layers(&cart, car), [None, Some(1), Some(2), None]);
            assert_eq!(shown(&cart, car, 81), Some(11), "its colour with it");
            assert!(reorder(&mut cart, car, 65, 66));
            assert_eq!(on_layers(&cart, car), [None, Some(2), Some(1), None]);
            prune(&mut cart, car);
            assert_eq!(total(&cart, &price), 600);
            assert!(reorder(&mut cart, car, 66, 65));
            assert!(reorder(&mut cart, car, 65, 64));
            assert_eq!(on_layers(&cart, car), [Some(1), None, Some(2), None]);
            prune(&mut cart, car);
            assert_eq!(cart, []);
        });
    }

    /// What the four layers show with the cart on.
    fn on_layers(cart: &[Node], car: &Car) -> [Option<u32>; 4] {
        LAYERS.map(|layer| shown(cart, car, layer))
    }

    /// `0x54FDB0`, `0x55C460` and `0x547570`: a unique stands alone. An
    /// ordinary vinyl over the car's unique clears it, a second joins the
    /// first, and in the cart a unique and an ordinary one drop each other,
    /// the car's own layers then showing again.
    #[test]
    fn a_unique_and_another_vinyl_are_never_on_together() {
        with_car(&[(66, 1000)], |car| {
            let mut cart = Vec::new();
            add_vinyl(&mut cart, car, 64, 1);
            assert_eq!(on_layers(&cart, car), [Some(1), None, None, None]);
            add_vinyl(&mut cart, car, 65, 2);
            assert_eq!(on_layers(&cart, car), [Some(1), Some(2), None, None]);
            assert_eq!(total(&cart, &price), 600);
            assert!(
                !reorder(&mut cart, car, 64, 65),
                "not until the unique is off the car"
            );
            add_vinyl(&mut cart, car, 64, 1001);
            assert_eq!(on_layers(&cart, car), [Some(1001), None, None, None]);
        });
        with_car(&[(65, 3)], |car| {
            let mut cart = Vec::new();
            add_vinyl(&mut cart, car, 64, 1000);
            assert_eq!(on_layers(&cart, car), [Some(1000), None, None, None]);
            add_vinyl(&mut cart, car, 66, 2);
            assert_eq!(on_layers(&cart, car), [None, Some(3), Some(2), None]);
            assert_eq!(cart, [(66, Some(2))]);
        });
    }

    /// `0x5477F0`: a layer's Remove. With a unique on, whichever layer was
    /// asked for, the car is left bare; a unique only in the cart goes from
    /// it, the car's vinyls kept but the asked layer's.
    #[test]
    fn a_remove_takes_the_unique_off_whole() {
        with_car(&[(66, 1000)], |car| {
            let mut cart = vec![(77, Some(5)), (PAINT_SLOT, Some(9))];
            remove_vinyl(&mut cart, car, 64);
            assert_eq!(on_layers(&cart, car), [None; 4]);
            assert_eq!(charge(&cart, &price), 200, "the paint alone");
        });
        with_car(&[(65, 3), (66, 4)], |car| {
            let mut cart = Vec::new();
            add_vinyl(&mut cart, car, 64, 1000);
            remove_vinyl(&mut cart, car, 65);
            assert_eq!(on_layers(&cart, car), [None, None, Some(4), None]);
            remove_vinyl(&mut cart, car, 67);
            assert_eq!(cart, [(65, None)], "nothing to take off");
        });
    }

    /// `0x55C370`: the vinyl under the cursor alone with a unique about.
    #[test]
    fn a_browsed_vinyl_is_shown_alone_with_a_unique() {
        with_car(&[(66, 1000)], |car| {
            assert!(browsed_alone(&[], car, 1));
            let mut cart = Vec::new();
            add_vinyl(&mut cart, car, 64, 1);
            assert!(!browsed_alone(&cart, car, 2), "the unique is off");
            assert!(browsed_alone(&cart, car, 1001));
        });
        with_car(&[(66, 1)], |car| assert!(!browsed_alone(&[], car, 2)));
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
