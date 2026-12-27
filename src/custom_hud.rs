//! The Car Specialties shop's Custom Gauges (item 74): the gauge set list
//! `UI_CustomHUDOverlay.fng` (`0x56C210`, handler `0x563CF0`) and
//! `UI_ChooseCustomHUD.fng`, which `0x56C210` pushes with it (`0x555D00`)
//! for the preview and which the colours then use, its handler `0x5644D0`
//! (read from the bytes of `SPEED2.EXE`).
//!
//! - **The list** (`0x56C210` on the parts overlay `0x56BF70`, `0x838560`
//!   1): the sets down the left in the `MINI_MASTER` column
//!   (`0x5435D0`), each slot the template's icon (`0x53C1F0` gives none);
//!   the highlighted set's name in `PART_NAME`, its language string or
//!   else its name, and its price in `PRICE` (`%$d`, `0x514280`) in the
//!   career outside the garage, hidden elsewhere (`0x548D20`). The bar's
//!   up arrow is hidden on the first set, the down arrow on the last
//!   (`0x56C210`); the package's own answers blink them, the up arrow on
//!   `PAD_UP`, the down arrow on either. Accept on a set whose `HUDINDEX`
//!   is not 0 opens the colours (`0xFD7C68D8` to this screen); on the
//!   stock set (index 0) it does nothing (`0x564182`).
//! - **The preview** (`0x5644D0` on the tick): `0x548D20` puts the
//!   highlighted set's `HUDINDEX` in `0x839BF0`; once the textures are in
//!   (`+0x54`) and it differs from the set shown (`+0x58`, -1 from the
//!   constructor `0x553770`), `0x549000` dresses the six objects in that
//!   set's art and `Show` runs on `Non_Interactive_Group`. The
//!   constructor hides the swatch row, the cursor and the two arrows
//!   (`0x53C560`) and `Redline` (`0x4954C0`), which nothing shows again;
//!   `0x549000` sets the speed's units (`3rdPersonSpeedUnits`). Nothing
//!   tints at the list (`0x53C620` runs from the colours alone): a layer
//!   backed out of goes white, and a purchase leaves for the shop's menu
//!   (`0x8ACAA8DF`), so the list's preview is always the art's own.
//! - **The colours** (`0x838560` 2, 3, 4): three layers in turn, "Choose
//!   Backing Color", "Choose Dial Color", "Choose Needle Color"
//!   (`0x5504D0`). A layer's swatches are the colour parts the career
//!   offers (`0x549280`: car slot `0xA4` for the backing, `0xA6` for the
//!   other two, both database slot 65's one list; `0x530940`: `0x52A1A0`
//!   on item 23 at the part's level, with the session's mode, the
//!   career's 6 in its garage too), one to a `PAINT_SWATCH_n` object.
//!   LEFT and RIGHT move along them, held at the ends, and every press
//!   stores the swatch under the cursor and tints the layer's two objects
//!   with it (`0x548E40`, `0x53C620` with its sixth argument 1). Accept
//!   goes to the next layer; on the third the question (`0x838560` 0,
//!   `0x9E382ECD` back to the list's handler). Back goes to the layer
//!   before, the one left white and its cursor on the first swatch; from
//!   the first, back to the list.
//! - **The question** (`0x563D5C` at `0x838560` 0): in the career the
//!   set's price (`0x514280`, no ownership asked), not enough money or the
//!   purchase; elsewhere the install. Yes fits the set (car slot `0xA3`)
//!   and the three stored colours: `0xA4` the backing, `0xA6` the dial,
//!   `0xA5` the needle; a colour never stored clears its slot. No (and the
//!   not-enough notice, `0xB4623F67`) goes back to the needle layer.
//! - **The stored colours** are three globals (`0x839C24`, `0x839C28`,
//!   `0x839C2C`) nothing clears: a layer left without a press keeps what
//!   an earlier visit stored.

use crate::car_specialties::Part;

/// The screen's package.
pub const PACKAGE: &str = "UI_ChooseCustomHUD.fng";

/// Its title text object (`0x5504D0`).
pub const TITLE: u32 = 0xDC0E_BA9C;

/// The swatch row's group, shown while the colours are chosen
/// (`0x53C4A0`'s `Show`, `0x53C560`'s `Hide`).
pub const SWATCH_GROUP: u32 = 0xDB28_5767;

/// The gauges' preview window, `Non_Interactive_Group` (`0x549000`).
pub const PREVIEW_GROUP: u32 = 0xED03_D1D3;

/// The cursor, `U2_Paint_HighLight` (`0x553770`).
pub const HIGHLIGHT: u32 = 0x9BA6_D658;

/// The cursor's place over a swatch: the swatch's own position plus
/// these (`0x553770` sets `+0xA0` 21 and `+0xA4` 130; `0x548E40`).
pub const HIGHLIGHT_OFFSET: [f32; 2] = [21.0, 130.0];

/// The arrows either side of the swatches (`0x553770`), which blink on a
/// move their way.
pub const LEFT_ARROW: u32 = 0xD1CD_A594;
pub const RIGHT_ARROW: u32 = 0x9345_E4A7;

/// The preview's redline mark, `Redline`, which the constructor hides
/// (`0x553770`) and nothing shows.
pub const REDLINE: u32 = 0x61D3_0442;

/// The preview's units, `3rdPersonSpeedUnits` (`0x549000`): the language's
/// "KM/H" (`0x8569A25F`) or "MPH" (`0x8569AB44`).
pub const UNITS: u32 = 0xC338_3B63;
pub fn units_key(kmh: bool) -> u32 {
    if kmh {
        0x8569_A25F
    } else {
        0x8569_AB44
    }
}

/// The swatch objects the package holds, `PAINT_SWATCH_1` to `_12`
/// (`0x549280` walks to 14; the last two are not in the package, so a
/// thirteenth colour is never shown).
pub const SWATCHES: usize = 12;

/// The swatch object `n`, from 0.
pub fn swatch_name(n: usize) -> String {
    format!("PAINT_SWATCH_{}", n + 1)
}

/// One of the three layers, in the order the screen asks them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    Backing,
    Dial,
    Needle,
}

impl Layer {
    pub const ALL: [Layer; 3] = [Layer::Backing, Layer::Dial, Layer::Needle];

    /// "Choose Backing Color", "Choose Dial Color", "Choose Needle Color".
    pub fn title(self) -> u32 {
        match self {
            Layer::Backing => 0x3A9C_CF4E,
            Layer::Dial => 0xDED7_CA79,
            Layer::Needle => 0x6A0B_254C,
        }
    }

    /// The car slot its colour is fitted to (`0x563CF0` on yes).
    pub fn car_slot(self) -> u16 {
        match self {
            Layer::Backing => 0xA4,
            Layer::Dial => 0xA6,
            Layer::Needle => 0xA5,
        }
    }

    /// The preview's two objects it tints, the tachometer's and the turbo
    /// gauge's (`0x53C620`): the faces, the dial's numbers and lines, the
    /// needles.
    pub fn objects(self) -> [u32; 2] {
        match self {
            Layer::Backing => [0x05D1_9F25, 0x6D5F_E871],
            Layer::Dial => [0x1D90_51AA, 0x19C9_9185],
            Layer::Needle => [0xF025_0DAC, 0x6D5E_CE44],
        }
    }
}

/// The set's texture each of a layer's two objects wears (`0x53C620`),
/// the tachometer's then the turbo gauge's; `top` the dial's top
/// (`feng::hud::dial_top`, the car's).
pub fn preview_textures(layer: Layer, set: u8, top: u32) -> [String; 2] {
    match layer {
        Layer::Backing => [
            format!("TACH_FILL_CUSTOM_{set:02}"),
            format!("3RDPERSON_TURBOFILL_CUSTOM_{set:02}"),
        ],
        Layer::Dial => [
            format!("3RDPERSON_{top}LINES_CUSTOM_{set:02}"),
            format!("3RDPERSON_TURBOLINES_CUSTOM_{set:02}"),
        ],
        Layer::Needle => [
            format!("3RDPERSON_RPMDIAL_CUSTOM_{set:02}"),
            format!("3RDPERSON_TURBODIAL_CUSTOM_{set:02}"),
        ],
    }
}

/// What the screen draws this frame.
pub struct Screen<'a> {
    /// The colours being chosen; `None` at the list, the preview alone.
    pub picker: Option<&'a Picker>,
    pub swatches: &'a [Swatch],
    /// The set's `HUDINDEX`.
    pub set: u8,
    /// The dial's top, rpm.
    pub top: u32,
    /// The layer's title, as the language reads it.
    pub title: Option<&'a str>,
    /// The arrow that blinks and how long since, ms.
    pub blink: Option<(Input, f32)>,
    /// The speed's units, as the language reads them.
    pub units: Option<&'a str>,
}

/// The arrows' `Blink`, ms.
const BLINK_MS: f32 = 400.0;

impl Screen<'_> {
    /// The package's changes: the preview shown, its six objects in the
    /// set's art, `Redline` hidden and the units (`0x553770`, `0x549000`);
    /// at the list the swatch row, the cursor and the arrows hidden
    /// (`0x53C560`) and the art white; on the colours the swatch row shown,
    /// the title, a swatch per colour and the rest hidden, the cursor over
    /// the layer's swatch, each layer in its colour or white (`0x548E40`,
    /// `0x53C620`).
    pub fn changes(&self, package: &crate::feng::Package) -> crate::feng::Changes {
        use crate::feng::feng_hash;
        let mut changes = crate::feng::Changes::default();
        changes.by_hash.entry(PREVIEW_GROUP).or_default().script = Some((feng_hash("Show"), 0.0));
        changes.by_hash.entry(REDLINE).or_default().hidden = Some(true);
        if let Some(units) = self.units {
            changes.by_hash.entry(UNITS).or_default().text = Some(units.to_string());
        }
        let Some(picker) = self.picker else {
            changes.by_hash.entry(SWATCH_GROUP).or_default().script =
                Some((feng_hash("Hide"), 0.0));
            for object in [HIGHLIGHT, LEFT_ARROW, RIGHT_ARROW] {
                changes.by_hash.entry(object).or_default().hidden = Some(true);
            }
            for layer in Layer::ALL {
                for (object, texture) in layer
                    .objects()
                    .into_iter()
                    .zip(preview_textures(layer, self.set, self.top))
                {
                    changes.by_hash.entry(object).or_default().texture = Some(feng_hash(&texture));
                }
            }
            return changes;
        };
        changes.by_hash.entry(SWATCH_GROUP).or_default().script = Some((feng_hash("Show"), 0.0));
        if let Some(title) = self.title {
            changes.by_hash.entry(TITLE).or_default().text = Some(title.to_string());
        }
        for n in 0..SWATCHES {
            let swatch = changes.object(&swatch_name(n));
            match self.swatches.get(n) {
                Some(Swatch { rgb: [r, g, b], .. }) => swatch.colour = Some([*r, *g, *b, 255]),
                None => swatch.hidden = Some(true),
            }
        }
        let at = picker.at();
        // The PC's mouse steps the colours by the two arrows (`0x5644D0`,
        // `+0xAC` and `+0xB0`). A tap on a swatch is ours: another one is
        // walked to and tried on, the current one accepted.
        crate::feng::touch_layout::set(
            package,
            crate::feng::touch_layout::Rows::Strip {
                stem: "PAINT_SWATCH_",
                selected: at,
                arrows: [LEFT_ARROW, RIGHT_ARROW],
            },
        );
        let place = self
            .swatches
            .get(at)
            .and_then(|_| {
                let hash = feng_hash(&swatch_name(at));
                package.objects.iter().find(|object| object.hash == hash)
            })
            .and_then(|object| Some((*object.rest_words.get(7)?, *object.rest_words.get(8)?)));
        let highlight = changes.by_hash.entry(HIGHLIGHT).or_default();
        match place {
            Some((x, y)) => {
                highlight.position = Some([
                    f32::from_bits(x) + HIGHLIGHT_OFFSET[0],
                    f32::from_bits(y) + HIGHLIGHT_OFFSET[1],
                ]);
            }
            None => highlight.hidden = Some(true),
        }
        for layer in Layer::ALL {
            let colour =
                picker.preview[layer as usize].map_or([255; 4], |[r, g, b]| [r, g, b, 255]);
            for (object, texture) in layer
                .objects()
                .into_iter()
                .zip(preview_textures(layer, self.set, self.top))
            {
                let entry = changes.by_hash.entry(object).or_default();
                entry.texture = Some(feng_hash(&texture));
                entry.colour = Some(colour);
            }
        }
        if let Some((side, ms)) = self.blink.filter(|&(_, ms)| ms < BLINK_MS) {
            let arrow = if side == Input::Left {
                LEFT_ARROW
            } else {
                RIGHT_ARROW
            };
            changes.by_hash.entry(arrow).or_default().script = Some((feng_hash("Blink"), ms));
        }
        changes
    }
}

/// The gauge sets' list's package (`0x56C210`).
pub const LIST_PACKAGE: &str = "UI_CustomHUDOverlay.fng";

/// The list's set name and price (`0x548D20`).
pub const PART_NAME: u32 = 0xD28B_9316;
pub const PRICE: u32 = 0x0380_B632;

/// The bar's arrows, `SideScrollBar_Arrow_1` above the column and `_2`
/// below it (`0x56C210`'s `+0xFC` and `+0x100`).
pub const UP_ARROW: u32 = 0x640F_0F22;
pub const DOWN_ARROW: u32 = 0x640F_0F23;

/// The frame round the column's template, `U2_MINI_ICON_HIGHLIGHT`, whose
/// `Init` chains to `ANIMATE` (1200 ms, chained to itself).
pub const LIST_HIGHLIGHT: u32 = 0xDA3C_4771;
const ANIMATE_MS: f32 = 1200.0;

/// What the list's Event Handler sends at 0 ms of its `Init` chain
/// (`0x0013C37B`): the column's objects run their opening script
/// (`0x5B0D9106`, 180 ms).
pub const OPENED: u32 = 0xBDFD_2DF9;

/// The pad's up and down, which the arrows answer with `Blink`.
pub const PAD_UP: u32 = 0x7261_9778;
pub const PAD_DOWN: u32 = 0x911C_0A4B;

/// Which of the bar's arrows the list hides (`0x56C210`): the up arrow on
/// the first set, else the down arrow on the last; `(up, down)`.
pub fn hidden_arrows(count: usize, selected: usize) -> (bool, bool) {
    if selected == 0 {
        (true, false)
    } else if selected + 1 >= count {
        (false, true)
    } else {
        (false, false)
    }
}

/// What the gauge sets' list draws this frame.
pub struct List<'a> {
    /// How many sets, the highlighted one and the column's slide.
    pub count: usize,
    pub selected: usize,
    pub slide: f32,
    /// The highlighted set's name: its language string, else its name.
    pub name: &'a str,
    /// Its price, in the career outside the garage; `None` hides it.
    pub price: Option<u32>,
    /// Since the list opened, ms.
    pub opened_ms: f32,
    /// The last up or down (`PAD_UP`, `PAD_DOWN`) and how long since, ms.
    pub press: Option<(u32, f32)>,
}

impl List<'_> {
    /// The package's changes: the opening and the arrows' blinks as its
    /// own answers run them, the column of sets, the frame's `ANIMATE`,
    /// the name and the price, the arrows at the ends hidden.
    pub fn changes(&self, package: &crate::feng::Package) -> crate::feng::Changes {
        use crate::feng::{deliver_at, feng_hash, mini_column, money, touch_layout};
        let mut changes = crate::feng::Changes::default();
        touch_layout::set(
            package,
            touch_layout::Rows::Browser {
                category: 0,
                part: Some(self.selected),
            },
        );
        deliver_at(&mut changes, package, OPENED, self.opened_ms);
        if let Some((message, ms)) = self.press {
            deliver_at(&mut changes, package, message, ms);
        }
        mini_column(&mut changes, package, self.count, self.selected, self.slide);
        changes.by_hash.entry(LIST_HIGHLIGHT).or_default().script =
            Some((feng_hash("ANIMATE"), self.opened_ms.rem_euclid(ANIMATE_MS)));
        changes.by_hash.entry(PART_NAME).or_default().text = Some(self.name.to_string());
        let price = changes.by_hash.entry(PRICE).or_default();
        match self.price {
            Some(amount) => price.text = Some(money(amount)),
            None => price.hidden = Some(true),
        }
        let (up, down) = hidden_arrows(self.count, self.selected);
        if up {
            changes.by_hash.entry(UP_ARROW).or_default().hidden = Some(true);
        }
        if down {
            changes.by_hash.entry(DOWN_ARROW).or_default().hidden = Some(true);
        }
        changes
    }
}

/// What Accept on a set of the list does (`0x563CF0` at `0x838560` 1):
/// a custom set opens the colours, the stock set nothing.
pub fn opens_colours(hud_index: u8) -> bool {
    hud_index != 0
}

/// A swatch: the colour part and its colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Swatch {
    pub hash: u32,
    pub rgb: [u8; 3],
}

/// A layer's swatches (`0x549280`): the parts offered, in the database's
/// order, each with its `RED`, `GREEN` and `BLUE`, as many as the package
/// has swatches for.
pub fn swatches<'a>(
    parts: impl IntoIterator<Item = &'a Part>,
    offered: impl Fn(&Part) -> bool,
) -> Vec<Swatch> {
    parts
        .into_iter()
        .filter(|part| offered(part))
        .filter_map(|part| {
            Some(Swatch {
                hash: part.hash,
                rgb: part.rgb()?,
            })
        })
        .take(SWATCHES)
        .collect()
}

/// The three stored colours (`0x839C24`, `0x839C28`, `0x839C2C`), by
/// layer; `None` a slot never stored, which the install clears.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stored(pub [Option<u32>; 3]);

impl Stored {
    /// The car slots and parts a yes fits, the set's slot aside.
    pub fn fitted(self) -> [(u16, Option<u32>); 3] {
        Layer::ALL.map(|layer| (layer.car_slot(), self.0[layer as usize]))
    }
}

/// A press on the colours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    Left,
    Right,
    Accept,
    Back,
}

/// What a press did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Nothing.
    None,
    /// A swatch stored (the cursor moved, or held at an end), and which
    /// arrow blinks, if it moved.
    Stored { blink: Option<Input> },
    /// On to another layer.
    Layer(Layer),
    /// The third layer accepted: the question.
    Confirm,
    /// Back from the first layer to the list.
    Leave,
}

/// The colours being chosen for one set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picker {
    /// The set's part.
    pub set: u32,
    pub layer: Layer,
    /// Each layer's swatch, from 0 (`0x553770` sets each to the first).
    pub cursor: [usize; 3],
    /// What each layer's objects show: `None` white, the art's own.
    pub preview: [Option<[u8; 3]>; 3],
}

impl Picker {
    /// The colours opened on a set (`0xFD7C68D8`): the first layer, every
    /// cursor on the first swatch, nothing tinted.
    pub fn new(set: u32) -> Self {
        Self {
            set,
            layer: Layer::Backing,
            cursor: [0; 3],
            preview: [None; 3],
        }
    }

    /// The cursor on the layer shown.
    pub fn at(&self) -> usize {
        self.cursor[self.layer as usize]
    }

    /// A press, with the layer's swatches; `stored` the globals.
    pub fn input(&mut self, input: Input, swatches: &[Swatch], stored: &mut Stored) -> Step {
        let layer = self.layer as usize;
        match input {
            Input::Left | Input::Right => {
                // `0x548E40`: no swatches, no list (`0x549280` returns
                // before it builds one).
                let Some(last) = swatches.len().checked_sub(1) else {
                    return Step::None;
                };
                let before = self.cursor[layer].min(last);
                let at = if input == Input::Left {
                    before.saturating_sub(1)
                } else {
                    (before + 1).min(last)
                };
                self.cursor[layer] = at;
                self.preview[layer] = Some(swatches[at].rgb);
                stored.0[layer] = Some(swatches[at].hash);
                Step::Stored {
                    blink: (at != before).then_some(input),
                }
            }
            Input::Accept => match self.layer {
                Layer::Backing => {
                    self.layer = Layer::Dial;
                    Step::Layer(Layer::Dial)
                }
                Layer::Dial => {
                    self.layer = Layer::Needle;
                    Step::Layer(Layer::Needle)
                }
                Layer::Needle => Step::Confirm,
            },
            Input::Back => {
                // `0x5645EE`: the layer left white, its cursor on the
                // first swatch, its stored colour kept.
                self.preview[layer] = None;
                self.cursor[layer] = 0;
                match self.layer {
                    Layer::Backing => Step::Leave,
                    Layer::Dial => {
                        self.layer = Layer::Backing;
                        Step::Layer(Layer::Backing)
                    }
                    Layer::Needle => {
                        self.layer = Layer::Dial;
                        Step::Layer(Layer::Dial)
                    }
                }
            }
        }
    }
}

/// The question on the third layer's Accept (`0x563D5C` at `0x838560`
/// 0): in the career the set's price whatever is owned, else the install.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Question {
    NotEnough { price: u32 },
    Buy { price: u32 },
    Install,
}

pub fn question(career: bool, price: u32, bank: u32) -> Question {
    if !career {
        Question::Install
    } else if bank < price {
        Question::NotEnough { price }
    } else {
        Question::Buy { price }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(n: u32) -> Vec<Swatch> {
        (0..n)
            .map(|i| Swatch {
                hash: 0x100 + i,
                rgb: [i as u8, 0, 0],
            })
            .collect()
    }

    /// `0x5644D0`'s Accept: the three layers in turn, then the question;
    /// its Back: the layer before, the one left white and on its first
    /// swatch, and from the first back to the list.
    #[test]
    fn the_layers_go_backing_dial_needle() {
        let swatches = row(5);
        let mut stored = Stored::default();
        let mut picker = Picker::new(7);
        assert_eq!(
            picker.input(Input::Accept, &swatches, &mut stored),
            Step::Layer(Layer::Dial)
        );
        assert_eq!(
            picker.input(Input::Right, &swatches, &mut stored),
            Step::Stored {
                blink: Some(Input::Right)
            }
        );
        assert_eq!(picker.preview[Layer::Dial as usize], Some([1, 0, 0]));
        assert_eq!(
            picker.input(Input::Accept, &swatches, &mut stored),
            Step::Layer(Layer::Needle)
        );
        assert_eq!(
            picker.input(Input::Accept, &swatches, &mut stored),
            Step::Confirm
        );
        assert_eq!(
            picker.input(Input::Back, &swatches, &mut stored),
            Step::Layer(Layer::Dial)
        );
        assert_eq!(
            picker.input(Input::Back, &swatches, &mut stored),
            Step::Layer(Layer::Backing)
        );
        // The dial left white and on its first swatch; its colour kept.
        assert_eq!(picker.preview[Layer::Dial as usize], None);
        assert_eq!(picker.cursor[Layer::Dial as usize], 0);
        assert_eq!(stored.0[Layer::Dial as usize], Some(0x101));
        assert_eq!(
            picker.input(Input::Back, &swatches, &mut stored),
            Step::Leave
        );
    }

    /// `0x548E40`: held at the ends, and every press stores the swatch
    /// under the cursor, a held one too; nothing with no swatches.
    #[test]
    fn a_press_stores_the_swatch_even_at_an_end() {
        let swatches = row(3);
        let mut stored = Stored::default();
        let mut picker = Picker::new(7);
        assert_eq!(
            picker.input(Input::Left, &swatches, &mut stored),
            Step::Stored { blink: None }
        );
        assert_eq!(stored.0[0], Some(0x100));
        for _ in 0..5 {
            picker.input(Input::Right, &swatches, &mut stored);
        }
        assert_eq!(picker.at(), 2);
        assert_eq!(stored.0[0], Some(0x102));
        assert_eq!(picker.input(Input::Left, &[], &mut stored), Step::None);
    }

    /// `0x563CF0`: the stock set opens nothing; the slots a yes fits are
    /// `0xA4` the backing, `0xA6` the dial and `0xA5` the needle.
    #[test]
    fn the_install_fits_backing_dial_needle() {
        assert!(!opens_colours(0));
        assert!(opens_colours(3));
        let stored = Stored([Some(1), Some(2), None]);
        assert_eq!(
            stored.fitted(),
            [(0xA4, Some(1)), (0xA6, Some(2)), (0xA5, None)]
        );
        assert_eq!(question(true, 500, 400), Question::NotEnough { price: 500 });
        assert_eq!(question(true, 500, 500), Question::Buy { price: 500 });
        assert_eq!(question(false, 500, 0), Question::Install);
    }

    /// The titles as English.bin reads them.
    #[test]
    fn the_titles_name_the_layers() {
        let Ok(english) = std::fs::read("../nfsu2/LANGUAGES/English.bin") else {
            return;
        };
        let strings = crate::language::Strings::parse(&english);
        let titles = Layer::ALL.map(|layer| strings.get(layer.title()));
        assert_eq!(
            titles,
            [
                Some("Choose Backing Color"),
                Some("Choose Dial Color"),
                Some("Choose Needle Color")
            ]
        );
    }

    /// The list hides the up arrow on the first set, else the down arrow on
    /// the last (`0x56C210`).
    #[test]
    fn the_lists_arrows_hide_at_its_ends() {
        assert_eq!(hidden_arrows(5, 0), (true, false));
        assert_eq!(hidden_arrows(5, 2), (false, false));
        assert_eq!(hidden_arrows(5, 4), (false, true));
        assert_eq!(hidden_arrows(1, 0), (true, false));
    }

    /// The list's objects by name, and what it draws on the package: the
    /// price only where given, the arrows at the ends, the frame's pulse.
    #[test]
    fn the_list_fills_the_overlay() {
        use crate::feng::feng_hash as bstring_hash;
        assert_eq!(bstring_hash("SideScrollBar_Arrow_1"), UP_ARROW);
        assert_eq!(bstring_hash("SideScrollBar_Arrow_2"), DOWN_ARROW);
        assert_eq!(bstring_hash("U2_MINI_ICON_HIGHLIGHT"), LIST_HIGHLIGHT);
        assert_eq!(bstring_hash("Redline"), REDLINE);
        assert_eq!(bstring_hash("3rdPersonSpeedUnits"), UNITS);
        let Some(package) = crate::feng::rest_check::package("FRONTEND/FrontB.lzc", LIST_PACKAGE)
        else {
            return;
        };
        let list = |selected, price| List {
            count: 12,
            selected,
            slide: 0.0,
            name: "Custom HUD 3",
            price,
            opened_ms: 1500.0,
            press: Some((PAD_DOWN, 100.0)),
        };
        let changes = list(0, Some(4000)).changes(&package);
        let at = |hash: u32| changes.by_hash.get(&hash).cloned().unwrap_or_default();
        assert_eq!(at(PART_NAME).text.as_deref(), Some("Custom HUD 3"));
        assert_eq!(at(PRICE).text, Some(crate::feng::money(4000)));
        assert_eq!(at(PRICE).hidden, None);
        assert_eq!(at(UP_ARROW).hidden, Some(true));
        assert_eq!(at(DOWN_ARROW).hidden, None);
        // `PAD_DOWN` blinks the lower arrow alone.
        assert_eq!(at(DOWN_ARROW).script, Some((bstring_hash("Blink"), 100.0)));
        assert_ne!(
            at(UP_ARROW).script.map(|(id, _)| id),
            Some(bstring_hash("Blink"))
        );
        assert_eq!(
            at(LIST_HIGHLIGHT).script,
            Some((bstring_hash("ANIMATE"), 300.0))
        );
        // Every slot of the column the package holds, twelve shown.
        let shown = crate::feng::slot_objects(&package, "PARTS_ICON")
            .iter()
            .filter(|object| changes.by_index.get(object).and_then(|c| c.hidden) == Some(false))
            .count();
        assert!(shown > 0 && shown <= 12, "{shown}");
        let changes = list(11, None).changes(&package);
        let at = |hash: u32| changes.by_hash.get(&hash).cloned().unwrap_or_default();
        assert_eq!(at(PRICE).hidden, Some(true));
        assert_eq!(at(UP_ARROW).hidden, None);
        assert_eq!(at(DOWN_ARROW).hidden, Some(true));
    }

    /// The preview at the list: the set's art in white with the swatch row,
    /// cursor, arrows and `Redline` hidden; on the colours the swatch row
    /// shown and the layer's colour.
    #[test]
    fn the_preview_shows_the_highlighted_set() {
        use crate::feng::feng_hash as bstring_hash;
        let Some(package) = crate::feng::rest_check::package("FRONTEND/FrontB.lzc", PACKAGE) else {
            return;
        };
        let screen = Screen {
            picker: None,
            swatches: &[],
            set: 3,
            top: 8500,
            title: None,
            blink: None,
            units: Some("MPH"),
        };
        let changes = screen.changes(&package);
        let at = |hash: u32| changes.by_hash.get(&hash).cloned().unwrap_or_default();
        assert_eq!(at(PREVIEW_GROUP).script, Some((bstring_hash("Show"), 0.0)));
        assert_eq!(at(SWATCH_GROUP).script, Some((bstring_hash("Hide"), 0.0)));
        for object in [HIGHLIGHT, LEFT_ARROW, RIGHT_ARROW, REDLINE] {
            assert_eq!(at(object).hidden, Some(true), "{object:08X}");
        }
        assert_eq!(at(UNITS).text.as_deref(), Some("MPH"));
        assert_eq!(
            at(0x1D90_51AA).texture,
            Some(bstring_hash("3RDPERSON_8500LINES_CUSTOM_03"))
        );
        assert_eq!(at(0x05D1_9F25).colour, None);
        let mut picker = Picker::new(1);
        let swatches = row(2);
        picker.input(Input::Right, &swatches, &mut Stored::default());
        let screen = Screen {
            picker: Some(&picker),
            swatches: &swatches,
            ..screen
        };
        let changes = screen.changes(&package);
        let at = |hash: u32| changes.by_hash.get(&hash).cloned().unwrap_or_default();
        assert_eq!(at(SWATCH_GROUP).script, Some((bstring_hash("Show"), 0.0)));
        assert_eq!(at(REDLINE).hidden, Some(true));
        assert_eq!(at(0x05D1_9F25).colour, Some([1, 0, 0, 255]));
    }

    /// The package's twelve swatches by name, and the screen's objects.
    #[test]
    fn the_swatches_are_the_packages() {
        use crate::feng::feng_hash as bstring_hash;
        assert_eq!(bstring_hash(&swatch_name(0)), 0x8D4E_68D4);
        assert_eq!(bstring_hash(&swatch_name(11)), 0x371B_8386);
        assert_eq!(bstring_hash("U2_Paint_HighLight"), HIGHLIGHT);
        assert_eq!(bstring_hash("Non_Interactive_Group"), PREVIEW_GROUP);
    }

    /// The colours under a finger: the arrows step one, another swatch is
    /// walked to and not taken, the current one accepted, a swatch past the
    /// colours no target.
    #[test]
    fn the_swatches_take_their_taps() {
        use crate::fe_touch::{capture, take_frame, tap, Step as Move, Tap};
        use crate::feng::rest_check::{fonts_and_strings, package};
        let Some((fonts, strings)) = fonts_and_strings() else {
            return;
        };
        let package = package("FRONTEND/FrontB.lzc", PACKAGE).expect(PACKAGE);
        let swatches = row(5);
        let mut stored = Stored::default();
        let mut picker = Picker::new(1);
        picker.input(Input::Right, &swatches, &mut stored);
        picker.input(Input::Right, &swatches, &mut stored);
        let _ = take_frame();
        let changes = Screen {
            picker: Some(&picker),
            swatches: &swatches,
            set: 3,
            top: 8500,
            title: None,
            blink: None,
            units: None,
        }
        .changes(&package);
        capture(
            &package,
            &crate::feng::quads(&package, &changes, &fonts, &strings),
        );
        let drawn = take_frame();
        let steps = |want: Tap| {
            let (rect, _) = *drawn
                .iter()
                .flat_map(|rows| &rows.targets)
                .find(|(_, tap)| *tap == want)
                .unwrap_or_else(|| panic!("{want:?} in {drawn:?}"));
            let at = [(rect[0] + rect[2]) * 0.5, (rect[1] + rect[3]) * 0.5];
            tap(&drawn, at).expect("a tap on it").1
        };
        let row = |index: usize, accept: bool| Tap::Row { index, accept };
        assert_eq!(steps(Tap::Left), vec![Move::Left]);
        assert_eq!(steps(Tap::Right), vec![Move::Right]);
        assert_eq!(steps(row(0, false)), vec![Move::Left, Move::Left]);
        assert_eq!(steps(row(4, false)), vec![Move::Right, Move::Right]);
        assert_eq!(steps(row(2, true)), vec![Move::Accept]);
        let rows = drawn
            .iter()
            .flat_map(|rows| &rows.targets)
            .filter(|(_, tap)| matches!(tap, Tap::Row { .. }))
            .count();
        assert_eq!(rows, 5);
    }
}
