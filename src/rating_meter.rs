//! The Visual Rating's meter (item 149, research note N6, `tools/research-next/
//! NEXT.md` "N6", `n6_ui.py`, `n6_handover.py`): the vertical bar, its
//! number and star that the original draws over seven shop screens, and the
//! ten stars of the career's status screen, from a rating.
//!
//! - **The widget** (`0x5104D0`, vtable `0x79B81C`): a baseline (`+0x4C`), a
//!   preview (`+0x50`) and whether the preview shows (`+4`). `0x55B1A0` sets
//!   them: the preview off, then the baseline if given, then the preview if
//!   given (shown), each followed by an update. The colour is the base
//!   `0xFFCAF48A`, the gain `0xFF80FF00` where the preview beats the
//!   baseline and the loss `0xFFCF8030` where it falls short (`0x54B000`).
//! - **The number** (`0x53DA10`): the shown rating with two decimals, and
//!   the bar's fraction, the rating less its floor, held between the slider's
//!   bounds, 0 and 1.
//! - **The bar** (`0x540C10`, `0x540E90`): a track as long as the base is
//!   wide less 44 either end, the tab at the fill's top and the fill from
//!   the track's foot, 0.95 of it at a fraction of 1; the begin and end caps
//!   hidden. The ten stars' bar is horizontal (`0x540D20`, padding 72).
//!   These are the inputs of FEng's own placement calls (`0x51D4D0`,
//!   `0x495590`): on an image they are its position and size words.
//! - **The stars** (`0x523650`): the full stars and the first halves of the
//!   baseline, and what the preview adds, by the game's own asymmetric
//!   branches: a nearest-half rounding would not do.
//! - **Where it is kept** (`0x55BC90`, `0x4B04C0`): the seven screens that
//!   keep the asset, the car browser's baseline alone.
//!
//! The package is `UI_Menu_Asset_Reputation.fng` (FrontB): [`changes`] places
//! its objects on the package as drawn. Every number is the research's
//! (`n6_ui.json`, the 22 host vectors of `n6_handover_spec.json`) and the
//! tests run against them.

use crate::feng::{self, Change, Changes, Package};

/// The three colours of the display (`0x5104D0` builds them with `0x4A9DD0`,
/// packed `A << 24 | R << 16 | G << 8 | B`).
pub const BASE: u32 = 0xFFCA_F48A;
pub const GAIN: u32 = 0xFF80_FF00;
pub const LOSS: u32 = 0xFFCF_8030;

/// Which colour a rating is shown in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tint {
    Base,
    Gain,
    Loss,
}

impl Tint {
    pub fn packed(self) -> u32 {
        match self {
            Tint::Base => BASE,
            Tint::Gain => GAIN,
            Tint::Loss => LOSS,
        }
    }

    /// The colour as red, green, blue and alpha bytes.
    pub fn rgba(self) -> [u8; 4] {
        let packed = self.packed();
        [
            (packed >> 16) as u8,
            (packed >> 8) as u8,
            packed as u8,
            (packed >> 24) as u8,
        ]
    }
}

/// What the meter shows (`0x54B000`, with `0x53DA10`).
#[derive(Clone, Debug, PartialEq)]
pub struct Meter {
    /// The preview's rating while it shows, else the baseline's.
    pub value: f32,
    /// `value` with two decimals (`%$.2f`).
    pub text: String,
    /// The value less its floor, held to the slider's bounds.
    pub fraction: f32,
    /// The fraction before this update (`+0x2C` of the slider).
    pub previous: f32,
    pub tint: Tint,
}

/// The meter for a baseline and a preview (`0x54B000`): `active` is the
/// widget's `+4`, the preview showing; `previous`, `low` and `high` are the
/// slider's (`+0x2C`, `+0x30` and `+0x2C` of the widget: 0 and 1 on the
/// meter and the stars).
pub fn meter(
    baseline: f32,
    preview: f32,
    active: bool,
    previous: f32,
    low: f32,
    high: f32,
) -> Meter {
    let value = if active { preview } else { baseline };
    let tint = if !active || preview == baseline {
        Tint::Base
    } else if preview < baseline {
        Tint::Loss
    } else {
        Tint::Gain
    };
    // `0x53DA10`: the integer floor of the input as a float, and what is
    // left of it, held to the bounds, the upper one first.
    let wide = f64::from(value);
    let mut fraction = (wide - wide.floor()) as f32;
    if fraction > high {
        fraction = high;
    }
    if fraction < low {
        fraction = low;
    }
    Meter {
        value,
        text: format!("{wide:.2}"),
        fraction,
        previous,
        tint,
    }
}

/// The meter of a baseline and, in a shop, the part under the cursor
/// (`None` where only the baseline is set: the car browser's).
pub fn meter_of(baseline: f32, preview: Option<f32>) -> Meter {
    meter(
        baseline,
        preview.unwrap_or(0.0),
        preview.is_some(),
        0.0,
        0.0,
        1.0,
    )
}

/// The widget's live fields (`0x5104D0` zeroes them and sets `+4`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Widget {
    pub active: bool,
    pub baseline: f32,
    pub preview: f32,
}

impl Default for Widget {
    fn default() -> Self {
        Self {
            active: true,
            baseline: 0.0,
            preview: 0.0,
        }
    }
}

impl Widget {
    /// `0x55B1A0(baseline, preview)`: the preview off, then the baseline if
    /// there is one (an update), then the preview (shown, an update). The
    /// widget as each update leaves it.
    pub fn set(&mut self, baseline: Option<f32>, preview: Option<f32>) -> Vec<Widget> {
        let mut updates = Vec::new();
        self.active = false;
        if let Some(baseline) = baseline {
            self.baseline = baseline;
            updates.push(*self);
        }
        if let Some(preview) = preview {
            self.active = true;
            self.preview = preview;
            updates.push(*self);
        }
        updates
    }

    pub fn meter(&self) -> Meter {
        meter(self.baseline, self.preview, self.active, 0.0, 0.0, 1.0)
    }
}

// ---------------------------------------------------------------------------
// The stars
// ---------------------------------------------------------------------------

/// A star's three objects.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Member {
    /// The first half (`REP_Half_Star_{2n-1}`).
    FirstHalf,
    /// The whole star: the backdrop object `0x6EC2F0DE + n - 1`.
    Full,
    /// The second half (`REP_Half_Star_{2n}`).
    SecondHalf,
}

/// One star object shown, in a colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shown {
    /// The star, 1 to 10.
    pub star: u8,
    pub member: Member,
    pub tint: Tint,
}

/// What `0x523650` does to the ten stars.
#[derive(Clone, Debug, PartialEq)]
pub enum Stars {
    /// A rating over 10 leaves them as they were (it returns at once).
    Unchanged,
    /// All hidden, then these shown, and the bar: the baseline's fraction,
    /// or the preview's added to it.
    Shown {
        objects: Vec<Shown>,
        bar: f32,
        bar_tint: Tint,
        delta: f32,
        baseline_fraction: f32,
    },
}

/// The stars of a baseline and a preview (`0x523650`). The baseline shows
/// its whole stars and, from half a star, the first half of the next. A
/// preview that beats it (and shows) colours the bar `GAIN`; over half a star
/// more it fills the second half the baseline's first half left, then whole
/// stars and a first half past a half (strictly) of what is left; less than
/// that it only lengthens the bar. A preview that equals or falls short, or
/// does not show, changes nothing but the baseline. Where the stars outrun
/// the ten (a rating the shipped data cannot give) or the rating is negative,
/// the stars stay as they were.
pub fn stars(baseline: f32, preview: f32, active: bool) -> Stars {
    if baseline > 10.0 || preview > 10.0 || baseline < 0.0 || preview < 0.0 {
        return Stars::Unchanged;
    }
    let (b, p) = (f64::from(baseline), f64::from(preview));
    let delta = (p - b) as f32;
    let mut index = b.floor() as i64;
    let fraction = (b - index as f64) as f32;
    let mut objects = Vec::new();
    let mut show = |at: i64, member: Member, tint: Tint| {
        if (0..10).contains(&at) {
            objects.push(Shown {
                star: at as u8 + 1,
                member,
                tint,
            });
        }
    };
    for each in 0..index {
        show(each, Member::Full, Tint::Base);
    }
    let half = f64::from(fraction) >= 0.5;
    if half {
        show(index, Member::FirstHalf, Tint::Base);
    }
    let mut bar = f64::from(fraction);
    let mut bar_tint = Tint::Base;
    let gain = f64::from(delta);
    if gain > 0.0 && active {
        bar_tint = Tint::Gain;
        if gain > 0.5 {
            let mut remaining = gain;
            if half {
                show(index, Member::SecondHalf, Tint::Gain);
                index += 1;
                remaining -= 0.5;
            }
            if remaining < 0.5 {
                bar = f64::from((remaining + f64::from(fraction)) as f32);
            } else {
                let whole = remaining.floor() as i64;
                let residual = (remaining - whole as f64) as f32;
                for each in index..index + whole {
                    show(each, Member::Full, Tint::Gain);
                }
                index += whole;
                if f64::from(residual) > 0.5 {
                    show(index, Member::FirstHalf, Tint::Gain);
                }
                bar = f64::from(residual);
            }
        }
    }
    objects.sort_by_key(|shown| (shown.star, shown.member));
    Stars::Shown {
        objects,
        bar: bar.clamp(0.0, 1.0) as f32,
        bar_tint,
        delta,
        baseline_fraction: fraction,
    }
}

// ---------------------------------------------------------------------------
// The bar's geometry
// ---------------------------------------------------------------------------

/// `0x7844F8`: where the vertical bar's x lies from its base's.
const VERTICAL_X: f32 = 4.0;
/// `0x787ADC`: the tab's x short of the fill's.
const TAB_X: f32 = 3.0;
/// `0x78A7DC`: how much of the track a full bar takes.
const TRACK_USED: f32 = 0.949_999_988_079_071;
/// `0x788220`: the fill's top short of the tab's centre.
const VERTICAL_Y: f32 = 7.0;
/// `0x7844C0`: the horizontal tab's y short of the fill's.
const HORIZONTAL_TAB_Y: f32 = 2.0;
/// The padding each end of the track: the meter's (`0x53D8F0`) and the
/// stars' bar's (`0x53DAA0`).
pub const METER_PADDING: f32 = 44.0;
pub const STARS_PADDING: f32 = 72.0;

fn store(value: f64) -> f32 {
    value as f32
}

/// What `0x540E90` hands FEng for the vertical bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vertical {
    /// The track's length, `0x3C` of the slider (`0x540C10`).
    pub length: f32,
    /// The tab's position inputs, x then y (`0x51D4D0`).
    pub tab: [f32; 2],
    /// The fill's width input (`0x495590`).
    pub fill_size: f32,
    /// The fill's position inputs, x then y.
    pub fill: [f32; 2],
}

/// The vertical bar (`0x540E90`) of a base `base_width` long (its image's
/// width word), at `(base_x, base_y)`, with the bar at `ratio`.
pub fn vertical(ratio: f32, base_width: f32, base_x: f32, base_y: f32, padding: f32) -> Vertical {
    let length = store(f64::from(base_width) - 2.0 * f64::from(padding));
    let foot = store(f64::from(length) * 0.5 + f64::from(base_y));
    let fill_x = store(f64::from(base_x) + f64::from(VERTICAL_X));
    let tab_x = store(f64::from(fill_x) - f64::from(TAB_X));
    let reach = f64::from(ratio) * f64::from(length) * f64::from(TRACK_USED);
    let lift = if f64::from(ratio) > 0.0 {
        f64::from(VERTICAL_Y)
    } else {
        0.0
    };
    let tab_y = store(f64::from(foot) - reach - lift);
    let fill_size = store(reach);
    let fill_y = store(f64::from(foot) - f64::from(fill_size) * 0.5 - f64::from(VERTICAL_Y));
    Vertical {
        length,
        tab: [tab_x, tab_y],
        fill_size,
        fill: [fill_x, fill_y],
    }
}

/// What `0x540D20` hands FEng for the horizontal bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Horizontal {
    pub length: f32,
    pub tab: [f32; 2],
    pub fill_size: f32,
    pub fill: [f32; 2],
}

/// The horizontal bar (`0x540D20`): the tab's y keeps the fill's before its
/// own store, so a base a hair off zero rounds as the x87 does.
pub fn horizontal(
    ratio: f32,
    base_width: f32,
    base_height: f32,
    base_x: f32,
    base_y: f32,
    tab_width: f32,
    tab_height: f32,
    padding: f32,
) -> Horizontal {
    let length = store(f64::from(base_width) - 2.0 * f64::from(padding));
    let tab_x = store(
        f64::from(ratio) * f64::from(length) - f64::from(tab_width) * 0.5
            + f64::from(padding)
            + f64::from(base_x),
    );
    let fill_y =
        f64::from(base_height) * 0.5 + f64::from(base_y) - f64::from(tab_height) * 0.5 + 1.0;
    Horizontal {
        length,
        tab: [tab_x, store(fill_y - f64::from(HORIZONTAL_TAB_Y))],
        fill_size: store(f64::from(ratio) * f64::from(length)),
        fill: [store(f64::from(base_x) + f64::from(padding)), store(fill_y)],
    }
}

// ---------------------------------------------------------------------------
// The package
// ---------------------------------------------------------------------------

/// The objects of `UI_Menu_Asset_Reputation.fng` the meter finds by name
/// (`0x53D8F0`): the slider's base, tab (`vr_slider`, which FEng's slider
/// calls its handle) and fill (`vr_handle`) with its two caps, and the
/// number and the star beside it.
pub mod object {
    pub const BASE: u32 = 0xB5F1_FFE1;
    pub const TAB: u32 = 0x22DA_C589;
    pub const FILL: u32 = 0x086D_B7D2;
    pub const BEGIN: u32 = 0x81A2_7C94;
    pub const END: u32 = 0x81A2_8A7D;
    pub const NUMBER: u32 = 0x171D_00CB;
    pub const STAR: u32 = 0x6EC2_F0DE;
}

/// The package's name, as FrontB holds it.
pub const PACKAGE: &str = "UI_Menu_Asset_Reputation.fng";

fn find(package: &Package, hash: u32, kind: u32) -> Option<usize> {
    package
        .objects
        .iter()
        .position(|object| object.hash == hash && object.kind == kind)
}

/// The package's objects, drawn as the meter has them (`0x54B000`): the tab
/// and the fill set by [`vertical`] on the base's own place and size, the
/// caps hidden, and the fill, the number and the star in the colour, the
/// number's text the rating. `None` where the package lacks one of the
/// objects.
pub fn changes(package: &Package, meter: &Meter) -> Option<Changes> {
    let base = find(package, object::BASE, feng::kind::IMAGE)?;
    let fill = find(package, object::FILL, feng::kind::IMAGE)?;
    for (hash, kind) in [
        (object::TAB, feng::kind::IMAGE),
        (object::BEGIN, feng::kind::IMAGE),
        (object::END, feng::kind::IMAGE),
        (object::NUMBER, feng::kind::STRING),
        (object::STAR, feng::kind::IMAGE),
    ] {
        find(package, hash, kind)?;
    }
    let words = package.objects[base].init_state();
    let bar = vertical(
        meter.fraction,
        feng::float(&words, 14),
        feng::float(&words, 7),
        feng::float(&words, 8),
        METER_PADDING,
    );
    let fill_height = feng::float(&package.objects[fill].init_state(), 15);
    let colour = meter.tint.rgba();
    let mut out = Changes::default();
    let mut put = |hash: u32, change: Change| {
        out.by_hash.insert(hash, change);
    };
    put(
        object::TAB,
        Change {
            position: Some(bar.tab),
            ..Change::default()
        },
    );
    put(
        object::FILL,
        Change {
            position: Some(bar.fill),
            size: Some([bar.fill_size, fill_height]),
            colour: Some(colour),
            ..Change::default()
        },
    );
    for hash in [object::BEGIN, object::END] {
        put(
            hash,
            Change {
                hidden: Some(true),
                ..Change::default()
            },
        );
    }
    put(
        object::NUMBER,
        Change {
            text: Some(meter.text.clone()),
            colour: Some(colour),
            ..Change::default()
        },
    );
    put(
        object::STAR,
        Change {
            hidden: Some(false),
            colour: Some(colour),
            ..Change::default()
        },
    );
    Some(out)
}

/// The status screen's stars' objects by name: the full star's backdrop
/// `0x6EC2F0DE + n - 1` and the halves `REP_Half_Star_{2n-1}` and `_{2n}`
/// (`0x53DAA0`), for the star `n`, 1 to 10.
pub fn star_object(star: u8, member: Member) -> u32 {
    match member {
        Member::Full => object::STAR + u32::from(star) - 1,
        Member::FirstHalf => feng::feng_hash(&format!("REP_Half_Star_{}", 2 * u32::from(star) - 1)),
        Member::SecondHalf => feng::feng_hash(&format!("REP_Half_Star_{}", 2 * u32::from(star))),
    }
}

/// The career status screen's stars and bar (`UI_Status_Career.fng`) as
/// `0x523650` leaves them: all thirty star objects hidden, those of `update`
/// shown in their colours, and the bar, whose track runs between the base's
/// edges less 72, set by [`horizontal`] from the base's left and top edges
/// (`0x51D070`) and placed by the tab's and the fill's sizes (`0x51D380` takes
/// an edge, not a centre), the fill and its caps in the bar's colour.
/// `None` where the screen's stars are left as they were or the package lacks
/// the bar.
pub fn star_changes(package: &Package, update: &Stars) -> Option<Changes> {
    let Stars::Shown {
        objects,
        bar,
        bar_tint,
        ..
    } = update
    else {
        return None;
    };
    let base = find(package, object::BASE, feng::kind::IMAGE)?;
    let tab = find(package, object::TAB, feng::kind::IMAGE)?;
    let fill = find(package, object::FILL, feng::kind::IMAGE)?;
    let words = |index: usize| package.objects[index].init_state();
    let (base_words, tab_words, fill_words) = (words(base), words(tab), words(fill));
    let (base_width, base_height) = (feng::float(&base_words, 14), feng::float(&base_words, 15));
    let left = store(f64::from(feng::float(&base_words, 7)) - f64::from(base_width) * 0.5);
    let top = store(f64::from(feng::float(&base_words, 8)) - f64::from(base_height) * 0.5);
    let (tab_width, tab_height) = (feng::float(&tab_words, 14), feng::float(&tab_words, 15));
    let fill_height = feng::float(&fill_words, 15);
    let geometry = horizontal(
        *bar,
        base_width,
        base_height,
        left,
        top,
        tab_width,
        tab_height,
        STARS_PADDING,
    );
    let centre = |edge: [f32; 2], width: f32, height: f32| {
        [
            store(f64::from(edge[0]) + f64::from(width) * 0.5),
            store(f64::from(edge[1]) + f64::from(height) * 0.5),
        ]
    };
    let mut out = Changes::default();
    for star in 1..=10u8 {
        for member in [Member::Full, Member::FirstHalf, Member::SecondHalf] {
            out.by_hash.insert(
                star_object(star, member),
                Change {
                    hidden: Some(true),
                    ..Change::default()
                },
            );
        }
    }
    for shown in objects {
        out.by_hash.insert(
            star_object(shown.star, shown.member),
            Change {
                hidden: Some(false),
                colour: Some(shown.tint.rgba()),
                ..Change::default()
            },
        );
    }
    out.by_hash.insert(
        object::TAB,
        Change {
            position: Some(centre(geometry.tab, tab_width, tab_height)),
            ..Change::default()
        },
    );
    out.by_hash.insert(
        object::FILL,
        Change {
            position: Some(centre(geometry.fill, geometry.fill_size, fill_height)),
            size: Some([geometry.fill_size, fill_height]),
            colour: Some(bar_tint.rgba()),
            ..Change::default()
        },
    );
    for cap in [object::BEGIN, object::END] {
        out.by_hash.insert(
            cap,
            Change {
                colour: Some(bar_tint.rgba()),
                ..Change::default()
            },
        );
    }
    Some(out)
}

// ---------------------------------------------------------------------------
// Where it is kept
// ---------------------------------------------------------------------------

/// The screens `0x55BC90` keeps the vertical meter on; every other name
/// takes it away (`0x53D8C0`).
pub const SHOP_SCREENS: [&str; 7] = [
    "UI_GenericParts_Browser.fng",
    "UI_ChoosePaintCategory.fng",
    "UI_Paint.fng",
    "UI_DecalMain.fng",
    "UI_ChooseSpinner.fng",
    "UI_Rims_Browser.fng",
    "UI_DecalsOverlay.fng",
];

/// What a screen does with the meter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    /// `0x557EC0`, then `0x55B1A0(original, preview)`: the car as it stands
    /// and the one the shop is showing.
    Shop,
    /// `0x4B04C0`'s ordinary car: `0x557EC0`, `0x511E00`, then
    /// `0x55B1A0(car, NULL)`.
    Browser,
    /// `0x53D8C0`.
    Removed,
}

impl Screen {
    pub fn visible(self) -> bool {
        self != Screen::Removed
    }
}

/// What `0x55BC90` does for the screen called `name`.
pub fn shop_screen(name: &str) -> Screen {
    if SHOP_SCREENS
        .iter()
        .any(|screen| screen.eq_ignore_ascii_case(name))
    {
        Screen::Shop
    } else {
        Screen::Removed
    }
}

/// What the car browser does (`0x4B04C0`): a car whose descriptor's `+0x930`
/// or `+0x931` is set takes the meter away.
pub fn car_browser(flag_930: bool, flag_931: bool) -> Screen {
    if flag_930 || flag_931 {
        Screen::Removed
    } else {
        Screen::Browser
    }
}

/// The shop screen a menu page draws (FrontB's `.fng`), for the pages the
/// runtime builds of the shops': the parts browser holds the Body shop's
/// slots and parts, the Specialties shop's rows and parts and the vinyl
/// categories and vinyls, `UI_Paint` the paint's areas and swatches and a
/// vinyl's colours. `None` for a page of no shop screen of these.
pub fn page_screen(page: crate::pause_menu::Page) -> Option<&'static str> {
    use crate::pause_menu::Page;
    Some(match page {
        Page::BodyShop
        | Page::BodyParts
        | Page::Specialties
        | Page::SpecialtyParts
        | Page::VinylCategories
        | Page::Vinyls => "UI_GenericParts_Browser.fng",
        Page::GraphicsShop => "UI_ChoosePaintCategory.fng",
        Page::PaintAreas | Page::Paint | Page::VinylColours => "UI_Paint.fng",
        Page::DecalZones => "UI_DecalMain.fng",
        Page::Decals => "UI_DecalsOverlay.fng",
        Page::Rims => "UI_Rims_Browser.fng",
        Page::Spinners => "UI_ChooseSpinner.fng",
        Page::VinylLayers => "UI_ChooseVinylLayer.fng",
        Page::RimBrands => "UI_ChooseRimBrand.fng",
        _ => return None,
    })
}

/// What the meter does on a menu page: [`Screen::Shop`] on the seven
/// screens the original keeps it on, [`Screen::Removed`] on the rest of the
/// shops' (the vinyl layers, the rim brands) and elsewhere.
pub fn page_meter(page: crate::pause_menu::Page) -> Screen {
    page_screen(page).map_or(Screen::Removed, shop_screen)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Of the menu's pages, the shops' screens that keep the meter show it,
    /// and the vinyl layers and rim brands, which the original's other names
    /// remove it on, and every page of no shop do not.
    #[test]
    fn the_meter_is_on_the_shops_the_original_keeps_it_on() {
        use crate::pause_menu::Page;
        let kept = [
            Page::BodyShop,
            Page::BodyParts,
            Page::Paint,
            Page::PaintAreas,
            Page::Specialties,
            Page::SpecialtyParts,
            Page::Rims,
            Page::Spinners,
            Page::VinylCategories,
            Page::Vinyls,
            Page::VinylColours,
            Page::DecalZones,
            Page::Decals,
            Page::GraphicsShop,
        ];
        for page in Page::ALL {
            assert_eq!(page_meter(page).visible(), kept.contains(&page), "{page:?}");
        }
        // Every one of the seven screens is reached by some page.
        for screen in SHOP_SCREENS {
            assert!(
                Page::ALL
                    .into_iter()
                    .any(|page| page_screen(page) == Some(screen)),
                "{screen}"
            );
        }
        assert_eq!(page_meter(Page::VinylLayers), Screen::Removed);
        assert_eq!(page_meter(Page::RimBrands), Screen::Removed);
        assert_eq!(page_meter(Page::Root), Screen::Removed);
        assert_eq!(page_meter(Page::Performance), Screen::Removed);
        assert_eq!(page_meter(Page::BodyParts), Screen::Shop);
        assert_eq!(page_meter(Page::GraphicsShop), Screen::Shop);
    }

    /// A shop with a part under the cursor: gain, loss or the base colour,
    /// and the number is the preview's.
    #[test]
    fn a_preview_decides_the_number_and_the_colour() {
        let mut widget = Widget::default();
        widget.set(Some(1.78), Some(2.5));
        let shown = widget.meter();
        assert_eq!((shown.text.as_str(), shown.tint), ("2.50", Tint::Gain));
        widget.set(Some(1.78), Some(1.2));
        let shown = widget.meter();
        assert_eq!((shown.text.as_str(), shown.tint), ("1.20", Tint::Loss));
        widget.set(Some(1.78), Some(1.78));
        assert_eq!(widget.meter().tint, Tint::Base);
        widget.set(Some(1.78), None);
        let shown = widget.meter();
        assert_eq!((shown.text.as_str(), shown.tint), ("1.78", Tint::Base));
        assert!((shown.fraction - 0.78).abs() < 1e-6);
        assert_eq!(meter_of(4.46, None), widget_with(4.46, None));
        // 10.00 shows an empty bar: the fraction is the rating less its floor.
        assert_eq!(meter_of(10.0, None).fraction, 0.0);
    }

    fn widget_with(baseline: f32, preview: Option<f32>) -> Meter {
        let mut widget = Widget::default();
        widget.set(Some(baseline), preview);
        widget.meter()
    }

    /// The package as FrontB holds it, if the install is here.
    fn reputation() -> Option<Package> {
        let raw = std::fs::read("../nfsu2/FRONTEND/FrontB.lzc").ok()?;
        let bundle = if raw.starts_with(b"JDLZ") {
            gizmo_nfs::compression::decompress(&raw).ok()?
        } else {
            raw
        };
        let (_, body) = feng::packages(&bundle)
            .into_iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(PACKAGE))?;
        Some(Package::parse(&body))
    }

    #[test]
    fn the_objects_are_found_by_their_names() {
        for (name, hash) in [
            ("vr_base", object::BASE),
            ("vr_slider", object::TAB),
            ("vr_handle", object::FILL),
            ("vr_Beg", object::BEGIN),
            ("vr_End", object::END),
        ] {
            assert_eq!(feng::feng_hash(name), hash, "{name}");
        }
        assert_eq!(object::NUMBER, 0x171D_00CB);
        assert_eq!(feng::feng_hash("REP_Half_Star_1"), 0x413F_8F29);
    }

    /// The career status screen's package, if the install is here.
    fn career_status() -> Option<Package> {
        let raw = std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN").ok()?;
        let bundle = if raw.starts_with(b"JDLZ") {
            gizmo_nfs::compression::decompress(&raw).ok()?
        } else {
            raw
        };
        let (_, body) = feng::packages(&bundle)
            .into_iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("UI_Status_Career.fng"))?;
        Some(Package::parse(&body))
    }

    /// The status screen's ten stars: a rating of 1.78 shows the first star
    /// and the first half of the second, the bar 0.78 of its track, and a
    /// preview over it the next stars in the gain's colour.
    #[test]
    fn the_status_screen_takes_the_stars() {
        let Some(package) = career_status() else {
            return;
        };
        for star in 1..=10u8 {
            for member in [Member::Full, Member::FirstHalf, Member::SecondHalf] {
                assert!(
                    find(&package, star_object(star, member), feng::kind::IMAGE).is_some(),
                    "star {star} {member:?}"
                );
            }
        }
        assert_eq!(star_object(1, Member::Full), 0x6EC2_F0DE);
        assert_eq!(
            star_object(2, Member::FirstHalf),
            feng::feng_hash("REP_Half_Star_3")
        );
        let changes = star_changes(&package, &stars(1.78, 1.78, false)).expect("the stars");
        let shown = changes
            .by_hash
            .iter()
            .filter(|(_, change)| change.hidden == Some(false))
            .map(|(hash, _)| *hash)
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(
            shown,
            [
                star_object(1, Member::Full),
                star_object(2, Member::FirstHalf)
            ]
            .into_iter()
            .collect()
        );
        assert_eq!(
            changes.by_hash[&star_object(1, Member::Full)].colour,
            Some(Tint::Base.rgba())
        );
        assert_eq!(
            changes.by_hash[&star_object(3, Member::Full)].hidden,
            Some(true)
        );
        // The base lies 390 wide at x 154: a track of 246 from 31. The tab
        // and the fill stand at 0.78 of it, the fill from its start.
        let track = 246.0_f32;
        let tab = changes.by_hash[&object::TAB].position.unwrap();
        assert!((tab[0] - (31.0 + 0.78 * track)).abs() < 0.05, "{tab:?}");
        let fill = &changes.by_hash[&object::FILL];
        let size = fill.size.unwrap();
        assert!((size[0] - 0.78 * track).abs() < 0.05, "{size:?}");
        let at = fill.position.unwrap();
        assert!((at[0] - (31.0 + size[0] * 0.5)).abs() < 0.05, "{at:?}");
        // A preview of 3.5 over 1.78 adds the second half's remainder and a
        // whole star in the gain's colour.
        let ahead = star_changes(&package, &stars(1.78, 3.5, true)).expect("the stars");
        assert_eq!(
            ahead.by_hash[&star_object(2, Member::SecondHalf)].colour,
            Some(Tint::Gain.rgba())
        );
        assert_eq!(ahead.by_hash[&object::FILL].colour, Some(Tint::Gain.rgba()));
        // Stars past the ten leave the screen as it was.
        assert!(star_changes(&package, &stars(11.0, 0.0, false)).is_none());
    }

    /// The package's own objects take the bar: the tab and the fill where
    /// `vertical` puts them on the base's place and size, the number's text
    /// and the colour on the fill, the number and the star.
    #[test]
    fn the_package_takes_the_bar() {
        let Some(package) = reputation() else {
            return;
        };
        let shown = meter_of(1.78, None);
        let changes = changes(&package, &shown).expect("the meter's objects");
        let base = &package.objects[find(&package, object::BASE, feng::kind::IMAGE).unwrap()];
        let words = base.init_state();
        // The base lies 237.87 long at (17.67, 30.30), 32 wide, turned a
        // quarter: a track of 149.87 from 105.23 up.
        assert!((feng::float(&words, 14) - 237.867).abs() < 0.01);
        assert!((feng::float(&words, 7) - 17.667).abs() < 0.01);
        assert!((feng::float(&words, 8) - 30.300).abs() < 0.01);
        let bar = vertical(
            shown.fraction,
            feng::float(&words, 14),
            17.666_656,
            30.300_354,
            44.0,
        );
        assert!((bar.length - 149.867).abs() < 0.01);
        let tab = changes.by_hash[&object::TAB].position.unwrap();
        assert!((tab[0] - 18.667).abs() < 0.01, "{tab:?}");
        assert!(
            (tab[1] - (105.234 - 0.78 * 149.867 * 0.95 - 7.0)).abs() < 0.05,
            "{tab:?}"
        );
        let fill = &changes.by_hash[&object::FILL];
        assert!((fill.size.unwrap()[0] - 0.78 * 149.867 * 0.95).abs() < 0.05);
        assert!((fill.size.unwrap()[1] - 5.8).abs() < 0.001);
        assert_eq!(fill.colour, Some(Tint::Base.rgba()));
        assert_eq!(
            changes.by_hash[&object::NUMBER].text.as_deref(),
            Some("1.78")
        );
        assert_eq!(changes.by_hash[&object::BEGIN].hidden, Some(true));
        assert_eq!(changes.by_hash[&object::END].hidden, Some(true));
        // Drawn (without a font the strings lay out no glyphs): the base,
        // the fill, the star's shadow and the star, the tab, and the label's
        // ten boxes and corners; the caps hidden. All on the 640 by 480
        // canvas, at its right.
        let fonts = std::collections::HashMap::new();
        let strings = crate::language::Strings::default();
        let quads = feng::quads(&package, &changes, &fonts, &strings);
        assert_eq!(quads.iter().filter(|quad| !quad.glyph).count(), 5 + 10);
        for quad in &quads {
            for corner in quad.corners {
                assert!((0.0..=640.0).contains(&corner[0]), "{corner:?}");
                assert!((0.0..=480.0).contains(&corner[1]), "{corner:?}");
            }
        }
        let base_at = quads
            .iter()
            .find(|quad| quad.object == find(&package, object::BASE, feng::kind::IMAGE).unwrap())
            .expect("the base is drawn");
        let centre_x = base_at.corners.iter().map(|corner| corner[0]).sum::<f32>() / 4.0;
        assert!(centre_x > 560.0, "the meter is at the right: {centre_x}");
    }
}
