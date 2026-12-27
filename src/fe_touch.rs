//! The front touch as the PC's mouse on the menus (item 197; a ruling of
//! 2026-11-08: touch only as a cursor or click select, not for moving
//! things like the camera).
//!
//! The PC reads its mouse once a frame (`0x5BF860` over DirectInput, the
//! position by `0x5BF750`) into the object at `0x8763D0`: the position on
//! the 640 by 480 canvas at `+4` and `+8`, the left button held (`+0x21`),
//! its press (`+0x22`: down this frame, up the last) and its release
//! (`+0x23`); the right's at `+0x24..0x26`, which stand in when the
//! buttons are swapped (`+0x20`). When anything changed the front end gets
//! `0x9803F6E2` (`0x5663B0`) and each screen tests its own objects:
//! `0x52D100` a press over an object, `0x52D090` the button held over it,
//! both through `0x52D020`, the point inside the object's rect
//! (`0x51D9F0`), its edges included, the point taken from the canvas's
//! centre (`0x797D50`, `0x78DA30`) as the rect is. The help bar
//! (`0x55DE00`) acts on a press over a button's icon ([`crate::help_bar`]).
//!
//! The Vita's front panel stands in for the left button: a finger down is
//! the button held, its first frame the press, at the finger's point on the
//! canvas. Nothing is dragged: no scroll bar's thumb (`0x538130`), no
//! camera; and with no finger there is no cursor, so the PC's hover
//! highlight (a moved mouse over a row) has no counterpart.

use crate::feng::{canvas, Package, Quad};

/// The front panel's span in its own units: 0 to 1919 across and 0 to
/// 1087 down (`sceTouchGetPanelInfo`'s front panel), the screen's 960 by
/// 544 at a half.
pub const PANEL: [f32; 2] = [1920.0, 1088.0];

/// A front panel report's point on the canvas (origin top left), where the
/// screen's centred canvas ([`canvas::to_screen`]) has it.
pub fn to_canvas(panel: [u16; 2], screen: [f32; 2]) -> [f32; 2] {
    let on_screen = [
        f32::from(panel[0]) * screen[0] / PANEL[0],
        f32::from(panel[1]) * screen[1] / PANEL[1],
    ];
    let (scale, margin) = (canvas::scale(screen), canvas::margin(screen));
    [(on_screen[0] - margin) / scale, on_screen[1] / scale]
}

/// The mouse's buttons as `0x5BF860` keeps them, from one frame to the
/// next.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Mouse {
    held: bool,
    at: [f32; 2],
}

/// One frame of [`Mouse`]: the left button held, pressed and released,
/// and where the finger is or was last.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Frame {
    pub held: bool,
    pub pressed: bool,
    pub released: bool,
    pub at: [f32; 2],
}

impl Mouse {
    /// `0x5BF860`: the finger's point this frame, `None` with no finger.
    pub fn update(&mut self, finger: Option<[f32; 2]>) -> Frame {
        let held = finger.is_some();
        if let Some(at) = finger {
            self.at = at;
        }
        let frame = Frame {
            held,
            pressed: held && !self.held,
            released: !held && self.held,
            at: self.at,
        };
        self.held = held;
        frame
    }
}

/// `0x52D020`: `point` inside `rect` (left, top, right, bottom), edges
/// included.
pub fn inside(rect: [f32; 4], point: [f32; 2]) -> bool {
    point[0] >= rect[0] && point[0] <= rect[2] && point[1] >= rect[1] && point[1] <= rect[3]
}

/// An object's rect as drawn (`0x51D9F0`): the bounds of its own quads;
/// `None` when it drew none (hidden, or at alpha 0).
pub fn object_rect(quads: &[Quad], object: usize) -> Option<[f32; 4]> {
    quads
        .iter()
        .filter(|quad| quad.object == object)
        .flat_map(|quad| quad.corners)
        .fold(None, |rect: Option<[f32; 4]>, [x, y]| {
            Some(match rect {
                None => [x, y, x, y],
                Some([l, t, r, b]) => [l.min(x), t.min(y), r.max(x), b.max(y)],
            })
        })
}

/// The first of `targets` holding `point`, in their order.
pub fn hit<T: Copy>(targets: &[([f32; 4], T)], point: [f32; 2]) -> Option<T> {
    targets
        .iter()
        .find(|(rect, _)| inside(*rect, point))
        .map(|&(_, target)| target)
}

/// What a tap on a menu lands on. The PC's base screen (`0x52FC40`, from
/// the screens' notify `0x556020`) keeps its items with their rects
/// (`+0x48`): a moved mouse over one makes it current (`0x51FEA0`,
/// `0x50DB10`), and a press goes to the current item (`+8`), an option's
/// `0x52D650` sending the screen Accept when the press is inside it. A
/// finger has no hover, so its press is both: the row made current, then
/// pressed. A row whose value steps by its arrows is made current only,
/// its arrows then stepping it; a screen's end arrows step its row as
/// `0x4FC1F0`'s `ScrollBar_Arrow_1` and `_2` do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tap {
    Row {
        index: usize,
        accept: bool,
    },
    Left,
    Right,
    /// A key's words: these menu bits pressed (`key_bits`).
    Key(u32),
    /// A key on a row of its own (a tuning slider's arrows and Tip): the
    /// row made current, then these menu bits pressed, as the mouse's move
    /// and press do there (`0x52D9F0`, `0x565050`).
    RowKey {
        index: usize,
        bits: u32,
    },
    /// A list's column head, by its column's number (the LAN lobby's,
    /// `lan_screens::Column`).
    Head(u8),
}

/// The rect of everything drawn of `names`' objects in `package`.
fn objects_rect(package: &Package, quads: &[Quad], names: &[String]) -> Option<[f32; 4]> {
    names
        .iter()
        .flat_map(|name| package.named(name))
        .filter_map(|object| object_rect(quads, object))
        .reduce(|[l, t, r, b], [l2, t2, r2, b2]| [l.min(l2), t.min(t2), r.max(r2), b.max(b2)])
}

/// An icon row's targets (`crate::feng::icon_screen`: slot `option_n`
/// holds row `n - 1`, slid to the selection): its end arrows first
/// (`SCROLLBAR_ARROW_1` and `_2`), then each slot drawn. A slot slid off
/// the window or past the rows draws nothing and is no target.
pub fn icon_targets(package: &Package, quads: &[Quad]) -> Vec<([f32; 4], Tap)> {
    let mut targets = Vec::new();
    for (name, tap) in [
        ("SCROLLBAR_ARROW_1", Tap::Left),
        ("SCROLLBAR_ARROW_2", Tap::Right),
    ] {
        if let Some(rect) = objects_rect(package, quads, &[name.to_string()]) {
            targets.push((rect, tap));
        }
    }
    for n in 1..=64 {
        let name = format!("option_{n}");
        if package.named(&name).is_empty() {
            break;
        }
        if let Some(rect) = objects_rect(package, quads, &[name]) {
            targets.push((
                rect,
                Tap::Row {
                    index: n - 1,
                    accept: true,
                },
            ));
        }
    }
    targets
}

/// An options list's targets (`crate::feng::options_list`,
/// `front_end_menu::mc_list_changes`): `slots` the rows' `n` top to
/// bottom, slot `k` holding row `first + k`. The focused row's
/// `LEFT_ARROW_n` and `RIGHT_ARROW_n` first, then each row's band, the
/// bounds of its slot's objects drawn (name, value, backing, arrows,
/// slider). `steps` has a word for each row, whether its value steps by its
/// arrows; a slot past the rows, or whose name drew nothing, is no row (a
/// slider's parts past the window stand at rest; the focused row's name
/// draws nothing at its pulse's alpha 0, for that frame).
pub fn list_targets(
    package: &Package,
    quads: &[Quad],
    slots: &[usize],
    first: usize,
    steps: &[bool],
) -> Vec<([f32; 4], Tap)> {
    let mut arrows = Vec::new();
    let mut rows = Vec::new();
    for (k, &n) in slots.iter().enumerate() {
        for (name, tap) in [
            (format!("LEFT_ARROW_{n}"), Tap::Left),
            (format!("RIGHT_ARROW_{n}"), Tap::Right),
        ] {
            if let Some(rect) = objects_rect(package, quads, &[name]) {
                arrows.push((rect, tap));
            }
        }
        let names = [
            "OPTION_NAME_",
            "OPTION_DATA_",
            "OPTION_BACKING_",
            "LEFT_ARROW_",
            "RIGHT_ARROW_",
            "SLIDER_BASE_",
        ]
        .map(|stem| format!("{stem}{n}"));
        let index = first + k;
        let Some(&stepped) = steps.get(index) else {
            continue;
        };
        if objects_rect(package, quads, &names[..1]).is_none() {
            continue;
        }
        if let Some(rect) = objects_rect(package, quads, &names) {
            rows.push((
                rect,
                Tap::Row {
                    index,
                    accept: !stepped,
                },
            ));
        }
    }
    arrows.extend(rows);
    arrows
}

/// A menu input a tap asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Up,
    Down,
    Left,
    Right,
    Accept,
    /// A key's menu bits.
    Key(u32),
    /// A column's head pressed.
    Head(u8),
}

/// The inputs a tap asks of a screen whose selection is `selected`, its
/// rows across (`across`, an icon row) or down (a list): a step at a time
/// to the row, then Accept if the row takes it; an arrow its step.
pub fn steps(tap: Tap, selected: usize, across: bool) -> Vec<Step> {
    match tap {
        Tap::Left => vec![Step::Left],
        Tap::Right => vec![Step::Right],
        Tap::Key(bits) => vec![Step::Key(bits)],
        Tap::RowKey { index, bits } => {
            let row = Tap::Row {
                index,
                accept: false,
            };
            let mut out = steps(row, selected, across);
            out.push(Step::Key(bits));
            out
        }
        Tap::Head(column) => vec![Step::Head(column)],
        Tap::Row { index, accept } => {
            let (back, on) = if across {
                (Step::Left, Step::Right)
            } else {
                (Step::Up, Step::Down)
            };
            let mut out = if index < selected {
                vec![back; selected - index]
            } else {
                vec![on; index - selected]
            };
            if accept {
                out.push(Step::Accept);
            }
            out
        }
    }
}

/// [`steps`] down a list whose `greyed` rows the cursor passes over
/// (`pause_menu::Menu::greyed`): a step for each row it can stop on between
/// the selection and the tapped row.
pub fn list_steps(tap: Tap, selected: usize, greyed: &[bool]) -> Vec<Step> {
    match tap {
        Tap::Row { index, accept } => {
            let stops = |rows: std::ops::Range<usize>| {
                rows.filter(|&at| !greyed.get(at).copied().unwrap_or(false))
                    .count()
            };
            let mut out = if index < selected {
                vec![Step::Up; stops(index..selected)]
            } else {
                vec![Step::Down; stops(selected + 1..index + 1)]
            };
            if accept {
                out.push(Step::Accept);
            }
            out
        }
        _ => steps(tap, selected, false),
    }
}

/// [`list_steps`] across an icon row whose `greyed` rows the cursor
/// passes over (free roam's Replay, `pause_menu::Menu::greyed`).
pub fn icon_steps(tap: Tap, selected: usize, greyed: &[bool]) -> Vec<Step> {
    match tap {
        Tap::Row { .. } => list_steps(tap, selected, greyed)
            .into_iter()
            .map(|step| match step {
                Step::Up => Step::Left,
                Step::Down => Step::Right,
                other => other,
            })
            .collect(),
        _ => steps(tap, selected, true),
    }
}

/// A list's targets less its `greyed` rows', which no tap takes, as the
/// original's list will not select a disabled row (`0x538530`).
pub fn without_greyed(targets: Vec<([f32; 4], Tap)>, greyed: &[bool]) -> Vec<([f32; 4], Tap)> {
    targets
        .into_iter()
        .filter(|(_, tap)| {
            !matches!(tap, Tap::Row { index, .. } if greyed.get(*index).copied().unwrap_or(false))
        })
        .collect()
}

/// How a screen's rows run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Axis {
    /// An icon row.
    Across,
    /// A list.
    #[default]
    Down,
    /// A grid this many across (the paint swatches).
    Grid(usize),
}

/// A screen's rows as drawn, for the next frame's tap: the targets, the
/// selection they were drawn at and their axis.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rows {
    pub targets: Vec<([f32; 4], Tap)>,
    pub selected: usize,
    pub axis: Axis,
}

/// The whole panel, for a screen that takes a tap anywhere.
pub const EVERYWHERE: [f32; 4] = [f32::MIN, f32::MIN, f32::MAX, f32::MAX];

impl Rows {
    /// A screen whose tap is one press wherever it lands.
    pub fn everywhere(tap: Tap) -> Rows {
        Rows {
            targets: vec![(EVERYWHERE, tap)],
            selected: 0,
            axis: Axis::Across,
        }
    }
}

/// Screens drawn in a frame are a few; past this the oldest goes.
const FRAME_SCREENS: usize = 8;

thread_local! {
    static FRAME: std::cell::RefCell<Vec<Rows>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// `package`'s rows once its quads are built, when a row drawer laid them
/// out (`crate::feng::touch_layout`): kept for [`take_frame`]. A question
/// holds the input while it is up (`0x5541C0`), so the rows of the screens
/// drawn under it go: a tap beside its box stepped the menu's row into it.
pub fn capture(package: &Package, quads: &[Quad]) {
    use crate::feng::touch_layout;
    if crate::help_bar::is_dialog(&package.name) {
        FRAME.with(|frame| frame.borrow_mut().clear());
    }
    for layout in touch_layout::take(package) {
        let rows = rows_of(package, quads, layout);
        FRAME.with(|frame| {
            let mut frame = frame.borrow_mut();
            if frame.len() >= FRAME_SCREENS {
                frame.remove(0);
            }
            frame.push(rows);
        });
    }
}

/// Rows drawn without a package (the port's own boxes), their targets
/// already on the canvas: kept for [`take_frame`] as [`capture`] keeps a
/// package's.
pub fn push_rows(rows: Rows) {
    FRAME.with(|frame| {
        let mut frame = frame.borrow_mut();
        if frame.len() >= FRAME_SCREENS {
            frame.remove(0);
        }
        frame.push(rows);
    });
}

/// A screen rect `[left, top, right, bottom]` in pixels on the canvas the
/// packages' targets are on ([`to_canvas`]'s mapping).
pub fn screen_rect_to_canvas(rect: [f32; 4], screen: [f32; 2]) -> [f32; 4] {
    let (scale, margin) = (canvas::scale(screen), canvas::margin(screen));
    [
        (rect[0] - margin) / scale,
        rect[1] / scale,
        (rect[2] - margin) / scale,
        rect[3] / scale,
    ]
}

/// A layout's targets in `quads`.
fn rows_of(package: &Package, quads: &[Quad], layout: crate::feng::touch_layout::Rows) -> Rows {
    use crate::feng::touch_layout::Rows as Layout;
    let slots = |name: &str| -> Vec<([f32; 4], Tap)> {
        crate::feng::slot_objects(package, name)
            .iter()
            .enumerate()
            .filter_map(|(index, &object)| {
                Some((
                    object_rect(quads, object)?,
                    Tap::Row {
                        index,
                        accept: true,
                    },
                ))
            })
            .collect()
    };
    match layout {
        Layout::Icons { selected } => Rows {
            targets: icon_targets(package, quads),
            selected,
            axis: Axis::Across,
        },
        Layout::Browser {
            category,
            part: None,
        } => Rows {
            targets: slots("CATEGORY_ICON"),
            selected: category,
            axis: Axis::Across,
        },
        Layout::Browser {
            part: Some(part), ..
        } => Rows {
            targets: slots("PARTS_ICON"),
            selected: part,
            axis: Axis::Down,
        },
        Layout::Grid { selected, columns } => Rows {
            targets: slots("PAINT_SWATCH_"),
            selected,
            axis: Axis::Grid(columns),
        },
        Layout::Buttons {
            focus,
            across,
            buttons,
        } => {
            let taps: Vec<(&[u32], Tap)> = buttons
                .iter()
                .enumerate()
                .map(|(index, hashes)| {
                    (
                        hashes.as_slice(),
                        Tap::Row {
                            index,
                            accept: true,
                        },
                    )
                })
                .collect();
            Rows {
                targets: hash_targets(package, quads, &taps),
                selected: focus,
                axis: if across { Axis::Across } else { Axis::Down },
            }
        }
        Layout::Slots {
            stems,
            first,
            count,
            selected,
            key: bits,
        } => {
            let mut targets = Vec::new();
            for n in 1..=64 {
                let names: Vec<String> = stems.iter().map(|stem| format!("{stem}{n}")).collect();
                if package.named(&names[0]).is_empty() {
                    break;
                }
                let index = first + n - 1;
                if index >= count || objects_rect(package, quads, &names[..1]).is_none() {
                    continue;
                }
                if let Some(rect) = objects_rect(package, quads, &names) {
                    targets.push((rect, Tap::RowKey { index, bits }));
                }
            }
            Rows {
                targets,
                selected,
                axis: Axis::Down,
            }
        }
        Layout::Objects {
            focus,
            across,
            buttons,
        } => Rows {
            targets: buttons
                .iter()
                .enumerate()
                .filter_map(|(index, objects)| {
                    let rect = objects
                        .iter()
                        .flat_map(|&object| subtree(package, object))
                        .filter_map(|at| object_rect(quads, at))
                        .reduce(|[l, t, r, b], [l2, t2, r2, b2]| {
                            [l.min(l2), t.min(t2), r.max(r2), b.max(b2)]
                        })?;
                    Some((
                        rect,
                        Tap::Row {
                            index,
                            accept: true,
                        },
                    ))
                })
                .collect(),
            selected: focus,
            axis: if across { Axis::Across } else { Axis::Down },
        },
        Layout::Column {
            name,
            selected,
            steps,
            pages,
        } => {
            use crate::pad_bindings::MenuAction;
            let arrows: [(&[u32], Tap); 4] = [
                (&steps[..1], Tap::Key(MenuAction::Up.button())),
                (&steps[1..], Tap::Key(MenuAction::Down.button())),
                (&pages[..1], Tap::Left),
                (&pages[1..], Tap::Right),
            ];
            let mut targets = hash_targets(package, quads, &arrows);
            targets.extend(
                crate::feng::slot_objects(package, &name)
                    .iter()
                    .enumerate()
                    .filter_map(|(index, &object)| {
                        Some((
                            object_rect(quads, object)?,
                            Tap::Row {
                                index,
                                accept: index == selected,
                            },
                        ))
                    }),
            );
            Rows {
                targets,
                selected,
                axis: Axis::Down,
            }
        }
        Layout::Strip {
            stem,
            selected,
            arrows,
        } => {
            let mut targets = hash_targets(
                package,
                quads,
                &[(&arrows[..1], Tap::Left), (&arrows[1..], Tap::Right)],
            );
            targets.extend(slots(stem).into_iter().map(|(rect, tap)| match tap {
                Tap::Row { index, .. } => (
                    rect,
                    Tap::Row {
                        index,
                        accept: index == selected,
                    },
                ),
                tap => (rect, tap),
            }));
            Rows {
                targets,
                selected,
                axis: Axis::Across,
            }
        }
        Layout::Keys { keys } => Rows {
            targets: keys
                .iter()
                .filter_map(|&(guid, bits)| {
                    (0..package.objects.len())
                        .filter(|&at| package.objects[at].guid == guid)
                        .find_map(|at| object_rect(quads, at))
                        .map(|rect| (rect, Tap::Key(bits)))
                })
                .collect(),
            selected: 0,
            axis: Axis::Across,
        },
        // Greyed rows take no tap, and the rest are numbered among the rows
        // the cursor stops on, the selection with them (never a greyed
        // row's, `pause_menu::Menu::set_vibration`), so `steps` counts the
        // stops between.
        Layout::List {
            slots,
            first,
            selected,
            steps,
            greyed,
        } => {
            let stop = |index: usize| {
                (0..index)
                    .filter(|&at| !greyed.get(at).copied().unwrap_or(false))
                    .count()
            };
            Rows {
                targets: without_greyed(
                    list_targets(package, quads, &slots, first, &steps),
                    &greyed,
                )
                .into_iter()
                .map(|(rect, tap)| match tap {
                    Tap::Row { index, accept } => (
                        rect,
                        Tap::Row {
                            index: stop(index),
                            accept,
                        },
                    ),
                    tap => (rect, tap),
                })
                .collect(),
                selected: stop(selected),
                axis: Axis::Down,
            }
        }
    }
}

/// `object` and every object under it, by package index.
pub fn subtree(package: &Package, object: usize) -> Vec<usize> {
    let mut out = Vec::new();
    let mut open = vec![object];
    while let Some(at) = open.pop() {
        // A package's tree holds each object once; the guard is for a bad
        // one.
        if at >= package.objects.len() || out.contains(&at) {
            continue;
        }
        out.push(at);
        open.extend(package.objects[at].children.iter().copied());
    }
    out
}

/// [`crate::feng::touch_layout::Rows::Keys`]' pairs from objects' hashes:
/// the first object of each hash's GUID and its bits.
pub fn hash_keys(package: &Package, keys: &[(u32, u32)]) -> Vec<(u32, u32)> {
    keys.iter()
        .filter_map(|&(hash, bits)| {
            let object = package.objects.iter().find(|o| o.hash == hash)?;
            (bits != 0).then_some((object.guid, bits))
        })
        .collect()
}

/// Lays out a screen's two arrows, `left` and `right` each by any of its
/// hashes, as its LEFT and RIGHT: the only things the PC's mouse has on it.
/// A hidden arrow draws nothing and takes no tap.
pub fn lay_out_arrows(package: &Package, left: &[u32], right: &[u32]) {
    use crate::pad_bindings::MenuAction;
    let keys: Vec<(u32, u32)> = left
        .iter()
        .map(|&hash| (hash, MenuAction::Left.button()))
        .chain(right.iter().map(|&hash| (hash, MenuAction::Right.button())))
        .collect();
    crate::feng::touch_layout::set(
        package,
        crate::feng::touch_layout::Rows::Keys {
            keys: hash_keys(package, &keys),
        },
    );
}

/// The rows captured since the last call, in the order drawn.
pub fn take_frame() -> Vec<Rows> {
    FRAME.with(|frame| std::mem::take(&mut *frame.borrow_mut()))
}

/// A tap at `point` on the screens drawn: the topmost (last drawn) holding
/// it, what it landed on and the steps it asks.
pub fn tap(drawn: &[Rows], point: [f32; 2]) -> Option<(Tap, Vec<Step>)> {
    drawn.iter().rev().find_map(|rows| {
        let tap = hit(&rows.targets, point)?;
        let walk = match rows.axis {
            Axis::Across => steps(tap, rows.selected, true),
            Axis::Down => steps(tap, rows.selected, false),
            Axis::Grid(columns) => grid_steps(tap, rows.selected, columns),
        };
        Some((tap, walk))
    })
}

/// [`steps`] on a grid `columns` across: across to the column, then down
/// or up to the row, as the swatches step (`pause_menu::grid_step`).
pub fn grid_steps(tap: Tap, selected: usize, columns: usize) -> Vec<Step> {
    let Tap::Row { index, accept } = tap else {
        return steps(tap, selected, true);
    };
    let columns = columns.max(1);
    let (from, to) = (
        (selected % columns, selected / columns),
        (index % columns, index / columns),
    );
    let mut out = steps(
        Tap::Row {
            index: to.0,
            accept: false,
        },
        from.0,
        true,
    );
    out.extend(steps(
        Tap::Row {
            index: to.1,
            accept,
        },
        from.1,
        false,
    ));
    out
}

/// The objects of `package` with each of `hashes`, as drawn, a target for
/// `tap`: a question's buttons, found by their hashes. A hash naming a group
/// takes what the group holds: a question's box (`BOX1`) draws nothing
/// itself, its middle and two ends do, and without them only the word on it
/// took a finger (runs 0432 and 0433: Quit's Yes missed eight times).
pub fn hash_targets(
    package: &Package,
    quads: &[Quad],
    buttons: &[(&[u32], Tap)],
) -> Vec<([f32; 4], Tap)> {
    buttons
        .iter()
        .filter_map(|&(hashes, tap)| {
            (0..package.objects.len())
                .filter(|&at| hashes.contains(&package.objects[at].hash))
                .flat_map(|at| subtree(package, at))
                .filter_map(|at| object_rect(quads, at))
                .reduce(|[l, t, r, b], [l2, t2, r2, b2]| {
                    [l.min(l2), t.min(t2), r.max(r2), b.max(b2)]
                })
                .map(|rect| (rect, tap))
        })
        .collect()
}

/// The bounds of the objects of `package` with any of `hashes` and of all
/// under them, as drawn: a row whose bar or button is a group of pieces.
pub fn hashes_rect(package: &Package, quads: &[Quad], hashes: &[u32]) -> Option<[f32; 4]> {
    (0..package.objects.len())
        .filter(|&at| hashes.contains(&package.objects[at].hash))
        .flat_map(|at| subtree(package, at))
        .filter_map(|at| object_rect(quads, at))
        .reduce(|[l, t, r, b], [l2, t2, r2, b2]| [l.min(l2), t.min(t2), r.max(r2), b.max(b2)])
}

/// `rect` at least `height` tall, about its middle: a list's row of text
/// to its row's pitch.
pub fn at_least_tall(rect: [f32; 4], height: f32) -> [f32; 4] {
    let (middle, half) = (
        (rect[1] + rect[3]) * 0.5,
        ((rect[3] - rect[1]).max(height)) * 0.5,
    );
    [rect[0], middle - half, rect[2], middle + half]
}

/// The box of the port's own notices over the boot menu (the save's report
/// and the shader compiler's, ours), `lines` of text, on the screen in its
/// pixels: a tap on it closes it, as X and CIRCLE do.
pub fn notice_box(lines: usize) -> [f32; 4] {
    let height = 40.0 + 22.0 * lines as f32;
    let top = ((544.0 - height) / 2.0).max(8.0);
    [24.0, top, 936.0, top + height]
}

/// A front panel report's point on the screen, in its pixels.
pub fn to_screen(panel: [u16; 2], screen: [f32; 2]) -> [f32; 2] {
    [
        f32::from(panel[0]) * screen[0] / PANEL[0],
        f32::from(panel[1]) * screen[1] / PANEL[1],
    ]
}

/// The keys of a line the port draws under its own boxes ("X Yes   CIRCLE
/// No"), each a target on the screen pressing its button: the line's
/// pieces apart by two spaces or more, each by its first word (X, CIRCLE,
/// SQUARE, TRIANGLE, L, R); `left` the line's left edge, `baseline` its
/// text's, `height` its letters', `width` a piece's width as drawn (ours:
/// the boxes are the port's, so are their keys).
pub fn key_targets(
    line: &str,
    left: f32,
    baseline: f32,
    height: f32,
    width: &dyn Fn(&str) -> f32,
) -> Vec<([f32; 4], u32)> {
    bound_key_targets(line, line, left, baseline, height, width)
}

/// [`key_targets`] for a line drawn on the buttons bound now
/// (`Bindings::menu_line`): each piece's key read from the line as
/// `written`, with the menus' own buttons, and placed where the `drawn`
/// line's piece is (the two have the same pieces, a bound button's word in
/// place of its default's).
pub fn bound_key_targets(
    written: &str,
    drawn: &str,
    left: f32,
    baseline: f32,
    height: f32,
    width: &dyn Fn(&str) -> f32,
) -> Vec<([f32; 4], u32)> {
    let pieces = |line: &str| {
        let mut out = Vec::new();
        let mut offset = 0usize;
        while offset < line.len() {
            let rest = &line[offset..];
            offset += rest.len() - rest.trim_start().len();
            if offset >= line.len() {
                break;
            }
            let rest = &line[offset..];
            let end = rest.find("  ").unwrap_or(rest.len());
            out.push((offset, offset + end));
            offset += end;
        }
        out
    };
    pieces(written)
        .into_iter()
        .zip(pieces(drawn))
        .filter_map(|((from, to), (at, end))| {
            let bits = key_bits(&written[from..to]);
            (bits != 0).then(|| {
                let x = left + width(&drawn[..at]);
                (
                    [
                        x - 6.0,
                        baseline - height - 6.0,
                        x + width(&drawn[at..end]) + 6.0,
                        baseline + height * 0.4 + 6.0,
                    ],
                    bits,
                )
            })
        })
        .collect()
}

/// A step as the menus' pressed bits (`pad_bindings::MenuAction::button`).
pub fn step_bits(step: Step) -> u32 {
    use crate::pad_bindings::MenuAction;
    match step {
        Step::Up => MenuAction::Up.button(),
        Step::Down => MenuAction::Down.button(),
        Step::Left => MenuAction::Left.button(),
        Step::Right => MenuAction::Right.button(),
        Step::Accept => MenuAction::Accept.button(),
        Step::Key(bits) => bits,
        // The front end's alone: no key does it.
        Step::Head(_) => 0,
    }
}

/// The menu bits of the key a line's words begin with (X, CIRCLE, SQUARE,
/// TRIANGLE, L, R), 0 for none: the port's own key lines and the World
/// Map's button words.
pub fn key_bits(words: &str) -> u32 {
    use crate::pad_bindings::MenuAction;
    match words.split_whitespace().next() {
        Some("X") => MenuAction::Accept.button(),
        Some("CIRCLE") => MenuAction::Back.button(),
        Some("SQUARE") => MenuAction::Option.button(),
        Some("TRIANGLE") => MenuAction::BackToo.button(),
        Some("L") => MenuAction::Previous.button(),
        Some("R") => MenuAction::Next.button(),
        _ => 0,
    }
}

/// The pad messages a press hands the screens (`0x52D170`), by their
/// names' `bStringHash`.
pub mod message {
    /// The screens' Accept, which the help bar sends its current button.
    pub const ACCEPT: u32 = 0x0C40_7210;
    /// `PAD_ACCEPT`.
    pub const PAD_ACCEPT: u32 = 0x4064_15E3;
    /// `PAD_BACK`.
    pub const PAD_BACK: u32 = 0x911A_B364;
    /// `PAD_BUTTON0`: Reset Keys To Default on the controller page.
    pub const PAD_BUTTON0: u32 = 0xC519_BFBF;
    /// `PAD_BUTTON1`.
    pub const PAD_BUTTON1: u32 = 0xC519_BFC0;
    /// `PAD_BUTTON4`: the tuning pages' Tip.
    pub const PAD_BUTTON4: u32 = 0xC519_BFC3;
    /// Test N2O Purge, Open/Close Hood and Doors: the parts screen
    /// (`0x568740`) hands it on as [`PAD_BUTTON1`].
    pub const PARTS_BUTTON: u32 = 0xC539_A4B0;
}

/// The tuning pages' Tip on the pad: SELECT, which their help bar leaves
/// free (it has no Quit Game, SELECT's elsewhere). The original's button
/// for it is the pad's fifth, which the Vita has none of (ours).
pub const TIP: u32 = crate::pad_bindings::CTRL_SELECT;

/// A pad message as the port's menus take it: the bits of
/// `pad_bindings::MenuAction::button`, whatever the menu bindings are.
/// `PAD_BUTTON4`, the tuning pages' Tip, is SELECT ([`TIP`]). `PAD_BUTTON0`
/// has no Vita control in the port (no Reset Keys To Default), so 0.
pub fn menu_bits(message: u32) -> u32 {
    use crate::pad_bindings::MenuAction;
    match message {
        message::ACCEPT | message::PAD_ACCEPT => MenuAction::Accept.button(),
        message::PAD_BACK => MenuAction::Back.button(),
        message::PAD_BUTTON1 | message::PARTS_BUTTON => MenuAction::Option.button(),
        message::PAD_BUTTON4 => TIP,
        _ => 0,
    }
}

/// The middle of the target that is the key `bits`, on a screen just
/// captured: for the screens' own tests.
#[cfg(test)]
pub(crate) fn key_at(drawn: &[Rows], bits: u32) -> Option<[f32; 2]> {
    drawn
        .iter()
        .flat_map(|rows| &rows.targets)
        .find(|(_, tap)| *tap == Tap::Key(bits))
        .map(|(rect, _)| [(rect[0] + rect[2]) * 0.5, (rect[1] + rect[3]) * 0.5])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pad_bindings::{CTRL_CIRCLE, CTRL_CROSS, CTRL_SQUARE};

    const SCREEN: [f32; 2] = [960.0, 544.0];

    #[test]
    fn the_panel_lands_on_the_centred_canvas() {
        // The screen's centre is the canvas's.
        let centre = to_canvas([960, 544], SCREEN);
        assert!((centre[0] - 320.0).abs() < 1e-3 && (centre[1] - 240.0).abs() < 1e-3);
        // The canvas's left edge is the margin in: 960 - 640 x 544/480 over
        // two, 117.33 screen pixels, 234.67 panel units.
        let left = to_canvas([235, 0], SCREEN);
        assert!(left[0].abs() < 0.2, "{left:?}");
        // The bottom right corner.
        let corner = to_canvas([1919, 1087], SCREEN);
        assert!(corner[1] > 479.0 && corner[1] <= 480.0, "{corner:?}");
        // Back again through the canvas's own mapping.
        let screen = canvas::to_screen([100.0, 400.0], SCREEN, canvas::Anchor::Centre);
        let panel = [(screen[0] * 2.0) as u16, (screen[1] * 2.0) as u16];
        let back = to_canvas(panel, SCREEN);
        assert!((back[0] - 100.0).abs() < 0.5 && (back[1] - 400.0).abs() < 0.5);
    }

    #[test]
    fn a_press_is_the_first_frame_down() {
        let mut mouse = Mouse::default();
        let first = mouse.update(Some([10.0, 20.0]));
        assert!(first.held && first.pressed && !first.released);
        let second = mouse.update(Some([12.0, 20.0]));
        assert!(second.held && !second.pressed);
        assert_eq!(second.at, [12.0, 20.0]);
        let up = mouse.update(None);
        assert!(!up.held && !up.pressed && up.released);
        // Lifted, the point stays where the finger was.
        assert_eq!(up.at, [12.0, 20.0]);
        assert_eq!(
            mouse.update(None),
            Frame {
                at: [12.0, 20.0],
                ..Frame::default()
            }
        );
    }

    #[test]
    fn the_rect_takes_its_edges() {
        let rect = [10.0, 20.0, 30.0, 40.0];
        assert!(inside(rect, [10.0, 20.0]));
        assert!(inside(rect, [30.0, 40.0]));
        assert!(!inside(rect, [30.1, 30.0]));
        assert!(!inside(rect, [20.0, 19.9]));
        let targets = [([0.0, 0.0, 50.0, 50.0], 1u32), ([0.0, 0.0, 10.0, 10.0], 2)];
        // The first in order wins where two overlap.
        assert_eq!(hit(&targets, [5.0, 5.0]), Some(1));
        assert_eq!(hit(&targets, [60.0, 5.0]), None);
    }

    #[test]
    fn an_object_is_the_bounds_of_its_quads() {
        let quad = |object, corners| Quad {
            corners,
            uv: [0.0; 4],
            colours: [[255; 4]; 4],
            texture: None,
            object,
            glyph: false,
        };
        let quads = [
            quad(3, [[10.0, 10.0], [20.0, 10.0], [20.0, 18.0], [10.0, 18.0]]),
            quad(4, [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]),
            quad(3, [[25.0, 12.0], [30.0, 12.0], [30.0, 16.0], [25.0, 16.0]]),
        ];
        assert_eq!(object_rect(&quads, 3), Some([10.0, 10.0, 30.0, 18.0]));
        assert_eq!(object_rect(&quads, 5), None);
    }

    #[test]
    fn a_grid_steps_across_then_down() {
        let row = |index| Tap::Row {
            index,
            accept: true,
        };
        // Swatch 3 to 45 on a row of 20: column 3 to 5, row 0 to 2.
        assert_eq!(
            grid_steps(row(45), 3, 20),
            vec![
                Step::Right,
                Step::Right,
                Step::Down,
                Step::Down,
                Step::Accept
            ]
        );
        assert_eq!(grid_steps(row(20), 21, 20), vec![Step::Left, Step::Accept]);
        assert_eq!(grid_steps(row(7), 7, 20), vec![Step::Accept]);
    }

    /// The parts browser as drawn: its categories across on the category
    /// screen, its parts down in the side column inside one.
    #[test]
    fn the_browser_targets_its_categories_then_its_parts() {
        use crate::feng::rest_check::{fonts_and_strings, package};
        use crate::feng::{column, parts_browser, IconRow, PartsBrowser, SideColumn};
        let Some((fonts, strings)) = fonts_and_strings() else {
            return;
        };
        let Some(browser) = package("FRONTEND/FrontB.lzc", "UI_GenericParts_Browser.fng") else {
            return;
        };
        let categories: Vec<IconRow> = (0..4)
            .map(|k| IconRow {
                icon: 0x2000 + k,
                label: format!("Category {k}"),
            })
            .collect();
        let draw = |parts: Option<(usize, usize, f32)>| {
            let mut side = SideColumn::default();
            side.step(&browser, parts.is_some(), 16.0);
            side.step(&browser, parts.is_some(), 300.0);
            let changes = parts_browser(
                &browser,
                &PartsBrowser {
                    header: "Parts".to_string(),
                    categories: categories.clone(),
                    category: 1,
                    parts,
                    column: side,
                    ..PartsBrowser::default()
                },
                300.0,
            );
            let quads = crate::feng::quads(&browser, &changes, &fonts, &strings);
            capture(&browser, &quads);
            take_frame()
        };
        let drawn = draw(None);
        assert_eq!(drawn.len(), 1);
        assert_eq!((drawn[0].selected, drawn[0].axis), (1, Axis::Across));
        assert!(drawn[0].targets.iter().any(|(_, tap)| *tap
            == Tap::Row {
                index: 1,
                accept: true
            }));
        let drawn = draw(Some((12, 3, column::target(3, 16.0))));
        assert_eq!(drawn.len(), 1);
        assert_eq!((drawn[0].selected, drawn[0].axis), (3, Axis::Down));
        let parts: Vec<usize> = drawn[0]
            .targets
            .iter()
            .filter_map(|(_, tap)| match tap {
                Tap::Row { index, .. } => Some(*index),
                _ => None,
            })
            .collect();
        assert!(parts.contains(&3), "{parts:?}");
        assert!(parts.iter().all(|&part| part < 12), "{parts:?}");
    }

    /// A list over an icon row (the decals', the Car Specialties shop's):
    /// the list's rows take the tap, the icons behind it none. A tap on one
    /// stepped the list nowhere and accepted the part it stood on.
    #[test]
    fn the_icons_behind_a_list_take_no_tap() {
        use crate::feng::rest_check::{fonts_and_strings, package};
        use crate::feng::{self, touch_layout};
        let Some((fonts, strings)) = fonts_and_strings() else {
            return;
        };
        for (rows, list) in [
            ("UI_DecalMain.fng", "UI_DecalsOverlay.fng"),
            ("UI_ICEMAIN.fng", "UI_IcePartsOverlay.fng"),
            ("UI_CustomNeonMain.fng", "UI_NeonPartsOverlay.fng"),
        ] {
            let (Some(rows), Some(list)) = (
                package("FRONTEND/FrontB.lzc", rows),
                package("FRONTEND/FrontB.lzc", list),
            ) else {
                return;
            };
            let icons = vec![
                feng::IconRow {
                    icon: 0x745E_E753,
                    label: "Row".to_string(),
                };
                3
            ];
            let across = |covered| {
                take_frame();
                let changes = feng::icon_screen(&rows, &icons, 1, 0.0, None, 0.0);
                if covered {
                    touch_layout::cover(&rows);
                }
                capture(&rows, &feng::quads(&rows, &changes, &fonts, &strings));
                let view = feng::PartsBrowser {
                    parts: Some((4, 2, 0.0)),
                    ..Default::default()
                };
                let changes = feng::parts_browser(&list, &view, 0.0);
                capture(&list, &feng::quads(&list, &changes, &fonts, &strings));
                take_frame()
                    .iter()
                    .filter(|rows| !rows.targets.is_empty())
                    .map(|rows| (rows.axis, rows.selected))
                    .collect::<Vec<_>>()
            };
            assert_eq!(across(false), [(Axis::Across, 1), (Axis::Down, 2)]);
            assert_eq!(across(true), [(Axis::Down, 2)], "{}", list.name);
        }
    }

    /// A question's two buttons as drawn, a list by its slots' stems, and
    /// the layouts kept apart by package and kind.
    #[test]
    fn the_buttons_and_slots_take_their_taps() {
        use crate::feng::rest_check::{fonts_and_strings, package};
        use crate::feng::touch_layout::{self, Rows as Layout};
        use crate::feng::ListRow;
        use crate::photo_shoot::question;
        let Some((fonts, strings)) = fonts_and_strings() else {
            return;
        };
        let Some(dialog) = package("FRONTEND/FrontB.lzc", "GenericDialog_SMALL.fng") else {
            return;
        };
        let changes = crate::photo_shoot::question_changes(false, false, 400.0, &strings);
        let quads = crate::feng::quads(&dialog, &changes, &fonts, &strings);
        let buttons = |focus| Layout::Buttons {
            focus,
            across: true,
            buttons: vec![
                vec![question::YES, question::YES_BOX],
                vec![question::NO, question::NO_BOX],
            ],
        };
        // The same kind twice for a package is the last alone.
        touch_layout::set(&dialog, buttons(0));
        touch_layout::set(&dialog, buttons(1));
        capture(&dialog, &quads);
        let drawn = take_frame();
        assert_eq!(drawn.len(), 1);
        assert_eq!((drawn[0].selected, drawn[0].axis), (1, Axis::Across));
        let taps: Vec<Tap> = drawn[0].targets.iter().map(|&(_, tap)| tap).collect();
        assert_eq!(
            taps,
            vec![
                Tap::Row {
                    index: 0,
                    accept: true
                },
                Tap::Row {
                    index: 1,
                    accept: true
                }
            ]
        );
        let centre = |r: [f32; 4]| [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0];
        // The whole box takes the finger, not the word on it alone: the taps
        // runs 0433 and the public build's missed.
        for (rect, _) in &drawn[0].targets {
            assert!(
                rect[2] - rect[0] > 250.0 && rect[3] - rect[1] > 38.0,
                "{rect:?}"
            );
        }
        let at = |point| tap(&drawn, point).map(|(tap, _)| tap);
        for x in [188.0, 195.0, 200.0, 206.0, 237.0] {
            for y in [299.0, 303.0, 314.0, 329.0] {
                assert_eq!(at([x, y]), Some(taps[0]), "{x} {y}");
            }
        }
        assert_eq!(at([488.0, 305.0]), Some(taps[1]));
        assert_eq!(at([188.0, 370.0]), None);
        let (_, walk) = tap(&drawn, centre(drawn[0].targets[0].0)).expect("Yes");
        assert_eq!(walk, vec![Step::Left, Step::Accept]);

        let Some(list) = package("FRONTEND/FrontB.lzc", "UI_Options.fng") else {
            return;
        };
        let rows: Vec<ListRow> = (0..9)
            .map(|k| ListRow {
                name: format!("Message {k}"),
                value: String::new(),
                arrows: false,
                slider: None,
                ours: false,
                greyed: false,
                value_colour: None,
                skip: false,
            })
            .collect();
        let changes = crate::feng::options_list(&list, &fonts, &rows, 2, 1, None, None, 300.0);
        let quads = crate::feng::quads(&list, &changes, &fonts, &strings);
        // Two kinds for one package: both kept, both taken.
        touch_layout::set(
            &list,
            Layout::Slots {
                stems: vec!["OPTION_NAME_".to_string(), "OPTION_DATA_".to_string()],
                first: 1,
                count: 5,
                selected: 2,
                key: TIP,
            },
        );
        touch_layout::set(&list, Layout::Keys { keys: Vec::new() });
        capture(&list, &quads);
        let drawn = take_frame();
        assert_eq!(drawn.len(), 3, "the list's own, the slots and the keys");
        let slots = drawn
            .iter()
            .find(|rows| rows.targets.len() == 4)
            .expect("rows 1 to 4 of the 5");
        let indices: Vec<usize> = slots
            .targets
            .iter()
            .filter_map(|(_, tap)| match tap {
                Tap::RowKey { index, bits: TIP } => Some(*index),
                _ => None,
            })
            .collect();
        assert_eq!(indices, vec![1, 2, 3, 4]);
        assert_eq!(
            key_bits("X GPS or Teleport"),
            crate::pad_bindings::CTRL_CROSS
        );
        assert_eq!(key_bits("Sticks: cursor, zoom"), 0);
    }

    #[test]
    fn a_key_line_presses_its_keys() {
        use crate::pad_bindings::{CTRL_CIRCLE, CTRL_CROSS};
        // Ten pixels a letter.
        let width = |text: &str| text.len() as f32 * 10.0;
        let keys = key_targets("X Yes   CIRCLE No", 196.0, 400.0, 16.0, &width);
        assert_eq!(keys.len(), 2);
        assert_eq!(keys[0].1, CTRL_CROSS);
        assert_eq!(keys[1].1, CTRL_CIRCLE);
        // "X Yes" from 196 to 246, "CIRCLE No" from 276 to 366.
        assert_eq!(hit(&keys, [220.0, 395.0]), Some(CTRL_CROSS));
        assert_eq!(hit(&keys, [300.0, 395.0]), Some(CTRL_CIRCLE));
        assert_eq!(hit(&keys, [262.0, 395.0]), None);
        assert_eq!(hit(&keys, [300.0, 300.0]), None);
        let only = key_targets("X OK", 0.0, 50.0, 16.0, &width);
        assert_eq!(only.len(), 1);
        assert!(key_targets("LEFT/RIGHT change", 0.0, 50.0, 16.0, &width).is_empty());
    }

    /// Run 0336: a line drawn on the bound buttons ("TRIANGLE Yes" for
    /// Accept on TRIANGLE) presses what its written word meant, where the
    /// drawn piece is.
    #[test]
    fn a_bound_key_line_presses_its_written_keys() {
        use crate::pad_bindings::{CTRL_CIRCLE, CTRL_CROSS};
        let width = |text: &str| text.len() as f32 * 10.0;
        let keys = bound_key_targets(
            "X Yes   CIRCLE No",
            "TRIANGLE Yes   CIRCLE No",
            196.0,
            400.0,
            16.0,
            &width,
        );
        assert_eq!(keys.len(), 2);
        assert_eq!(keys[0].1, CTRL_CROSS);
        // "TRIANGLE Yes" from 196 to 316, "CIRCLE No" from 346 to 436.
        assert_eq!(hit(&keys, [300.0, 395.0]), Some(CTRL_CROSS));
        assert_eq!(hit(&keys, [400.0, 395.0]), Some(CTRL_CIRCLE));
        assert_eq!(hit(&keys, [331.0, 395.0]), None);
    }

    #[test]
    fn a_tap_steps_to_its_row() {
        let row = |index, accept| Tap::Row { index, accept };
        assert_eq!(
            steps(row(3, true), 1, true),
            vec![Step::Right, Step::Right, Step::Accept]
        );
        assert_eq!(
            steps(row(0, true), 2, false),
            vec![Step::Up, Step::Up, Step::Accept]
        );
        // The current row is pressed at once; a value row only made current.
        assert_eq!(steps(row(1, true), 1, false), vec![Step::Accept]);
        assert_eq!(steps(row(4, false), 2, false), vec![Step::Down, Step::Down]);
        assert_eq!(steps(Tap::Left, 5, false), vec![Step::Left]);
        assert_eq!(steps(Tap::Right, 0, true), vec![Step::Right]);
    }

    /// A greyed row (Feedback with no controller that vibrates) takes no
    /// tap, and a tap past it steps as the cursor does, over it.
    #[test]
    fn a_tap_passes_over_a_greyed_row() {
        let row = |index, accept| Tap::Row { index, accept };
        let greyed = [false, false, true, false];
        assert_eq!(list_steps(row(3, false), 1, &greyed), vec![Step::Down]);
        assert_eq!(
            list_steps(row(0, true), 3, &greyed),
            vec![Step::Up, Step::Up, Step::Accept]
        );
        assert_eq!(list_steps(row(1, false), 0, &greyed), vec![Step::Down]);
        assert_eq!(list_steps(Tap::Left, 3, &greyed), vec![Step::Left]);
        let targets = (0..4).map(|index| ([0.0; 4], row(index, false))).collect();
        let kept: Vec<Tap> = without_greyed(targets, &greyed)
            .into_iter()
            .map(|(_, tap)| tap)
            .collect();
        assert_eq!(kept, vec![row(0, false), row(1, false), row(3, false)]);
        // Across, free roam's pause: Options, Replay greyed, Quit.
        let greyed = [false, false, false, false, true, false];
        assert_eq!(
            icon_steps(row(5, true), 3, &greyed),
            vec![Step::Right, Step::Accept]
        );
        assert_eq!(
            icon_steps(row(3, true), 5, &greyed),
            vec![Step::Left, Step::Accept]
        );
        assert_eq!(icon_steps(Tap::Right, 3, &greyed), vec![Step::Right]);
    }

    /// The main menu's icon row as drawn: the centre slot is the selected
    /// row, the next to its right; no left end arrow on the first.
    #[test]
    fn the_icon_row_targets_its_slots() {
        use crate::feng::rest_check::{fonts_and_strings, package};
        use crate::feng::IconRow;
        let Some((fonts, strings)) = fonts_and_strings() else {
            return;
        };
        let Some(main) = package("FRONTEND/FrontB.lzc", "UI_Main.fng") else {
            return;
        };
        let rows: Vec<IconRow> = (0..5)
            .map(|k| IconRow {
                icon: 0x1000 + k,
                label: format!("Row {k}"),
            })
            .collect();
        let changes = crate::feng::icon_screen(&main, &rows, 0, 0.0, None, 0.0);
        let quads = crate::feng::quads(&main, &changes, &fonts, &strings);
        let targets = icon_targets(&main, &quads);
        assert!(!targets.iter().any(|(_, tap)| *tap == Tap::Left));
        let rect_of = |index| {
            targets
                .iter()
                .find(|(_, tap)| {
                    *tap == Tap::Row {
                        index,
                        accept: true,
                    }
                })
                .map(|(rect, _)| *rect)
        };
        let first = rect_of(0).expect("the selected slot drawn");
        let second = rect_of(1).expect("the next slot drawn");
        let centre = |r: [f32; 4]| [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0];
        assert!(centre(second)[0] > centre(first)[0]);
        assert!((centre(first)[0] - 320.0).abs() < 60.0, "{first:?}");
        assert_eq!(
            hit(&targets, centre(second)),
            Some(Tap::Row {
                index: 1,
                accept: true
            })
        );
    }

    /// The settings list as drawn from its second row: each band is its
    /// row, the focused value row's arrows step it and it is only made
    /// current.
    #[test]
    fn the_list_targets_its_rows_and_arrows() {
        use crate::feng::rest_check::{fonts_and_strings, package};
        use crate::feng::ListRow;
        let Some((fonts, strings)) = fonts_and_strings() else {
            return;
        };
        let Some(list) = package("FRONTEND/FrontB.lzc", "UI_Options.fng") else {
            return;
        };
        let rows: Vec<ListRow> = (0..9)
            .map(|k| ListRow {
                name: format!("Setting {k}"),
                value: "On".to_string(),
                arrows: k % 2 == 0,
                slider: None,
                ours: false,
                greyed: false,
                value_colour: None,
                skip: false,
            })
            .collect();
        let (selected, first) = (4, 1);
        let changes =
            crate::feng::options_list(&list, &fonts, &rows, selected, first, None, None, 300.0);
        let quads = crate::feng::quads(&list, &changes, &fonts, &strings);
        let slots: Vec<usize> = (1..=crate::feng::list::SLOTS).collect();
        let steps: Vec<bool> = rows.iter().map(|row| row.arrows).collect();
        let targets = list_targets(&list, &quads, &slots, first, &steps);
        let lefts = targets.iter().filter(|(_, tap)| *tap == Tap::Left).count();
        let rights = targets.iter().filter(|(_, tap)| *tap == Tap::Right).count();
        assert_eq!((lefts, rights), (1, 1), "the focused row's arrows alone");
        let bands: Vec<_> = targets
            .iter()
            .filter_map(|&(rect, tap)| match tap {
                Tap::Row { index, accept } => Some((rect, index, accept)),
                _ => None,
            })
            .collect();
        assert_eq!(
            bands.iter().map(|&(_, index, _)| index).collect::<Vec<_>>(),
            (first..first + crate::feng::list::VISIBLE).collect::<Vec<_>>()
        );
        for pair in bands.windows(2) {
            assert!(pair[1].0[1] > pair[0].0[1], "rows top to bottom");
        }
        let centre = |r: [f32; 4]| [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0];
        let (rect, index, accept) = bands[selected - first];
        assert_eq!(index, selected);
        assert!(!accept, "a value row is made current only");
        assert_eq!(
            hit(&targets, centre(rect)),
            Some(Tap::Row {
                index: selected,
                accept: false
            })
        );
        let (_, odd, accept) = bands[0];
        assert_eq!((odd, accept), (1, true));
        // Over the focused row's 1200 ms pulse its name draws but at the dip.
        let missed = (0..12)
            .filter(|&k| {
                let changes = crate::feng::options_list(
                    &list,
                    &fonts,
                    &rows,
                    selected,
                    first,
                    None,
                    None,
                    k as f32 * 100.0,
                );
                let quads = crate::feng::quads(&list, &changes, &fonts, &strings);
                !list_targets(&list, &quads, &slots, first, &steps)
                    .iter()
                    .any(|(_, tap)| matches!(tap, Tap::Row { index, .. } if *index == selected))
            })
            .count();
        assert!(
            missed <= 1,
            "the focused row missed at {missed} of 12 moments"
        );
        let changes =
            crate::feng::options_list(&list, &fonts, &rows, selected, first, None, None, 300.0);
        let quads = crate::feng::quads(&list, &changes, &fonts, &strings);
        // The list laid itself out for the capture: the same targets.
        capture(&list, &quads);
        let drawn = take_frame();
        assert_eq!(drawn.len(), 1);
        assert_eq!(drawn[0].targets, targets);
        assert_eq!((drawn[0].selected, drawn[0].axis), (selected, Axis::Down));
        let (landed, walk) = tap(&drawn, centre(bands[0].0)).expect("the first band");
        assert_eq!(
            landed,
            Tap::Row {
                index: 1,
                accept: true
            }
        );
        assert_eq!(walk, vec![Step::Up, Step::Up, Step::Up, Step::Accept]);
        assert!(take_frame().is_empty());
        // Another package's quads take nothing of the layout.
        let _ = crate::feng::options_list(&list, &fonts, &rows, 0, 0, None, None, 0.0);
        let Some(other) = package("FRONTEND/FrontB.lzc", "UI_Main.fng") else {
            return;
        };
        capture(&other, &[]);
        assert!(take_frame().is_empty());
    }

    /// A key on a row walks to the row and presses there.
    #[test]
    fn a_rows_key_walks_to_it_first() {
        let tap = Tap::RowKey {
            index: 3,
            bits: TIP,
        };
        assert_eq!(
            steps(tap, 1, false),
            vec![Step::Down, Step::Down, Step::Key(TIP)]
        );
        assert_eq!(steps(tap, 3, false), vec![Step::Key(TIP)]);
        assert_eq!(step_bits(Step::Key(TIP)), TIP);
    }

    #[test]
    fn the_messages_are_the_menus_buttons() {
        assert_eq!(menu_bits(message::ACCEPT), CTRL_CROSS);
        assert_eq!(menu_bits(message::PAD_ACCEPT), CTRL_CROSS);
        assert_eq!(menu_bits(message::PAD_BACK), CTRL_CIRCLE);
        assert_eq!(menu_bits(message::PAD_BUTTON1), CTRL_SQUARE);
        assert_eq!(menu_bits(message::PARTS_BUTTON), CTRL_SQUARE);
        assert_eq!(menu_bits(message::PAD_BUTTON0), 0);
        assert_eq!(menu_bits(message::PAD_BUTTON4), TIP);
        assert_eq!(TIP, crate::pad_bindings::CTRL_SELECT);
        // The names' hashes.
        let hash = |name: &str| {
            name.bytes().fold(u32::MAX, |h, c| {
                h.wrapping_mul(33).wrapping_add(u32::from(c))
            })
        };
        assert_eq!(hash("PAD_ACCEPT"), message::PAD_ACCEPT);
        assert_eq!(hash("PAD_BACK"), message::PAD_BACK);
        assert_eq!(hash("PAD_BUTTON0"), message::PAD_BUTTON0);
        assert_eq!(hash("PAD_BUTTON1"), message::PAD_BUTTON1);
        assert_eq!(hash("PAD_BUTTON4"), message::PAD_BUTTON4);
    }

    fn centre(rect: [f32; 4]) -> [f32; 2] {
        [(rect[0] + rect[2]) * 0.5, (rect[1] + rect[3]) * 0.5]
    }

    /// The camera screen's tabs, each its box and its text, top to bottom,
    /// a tap stepping to the tab and pressing it; the board shown its
    /// message's key; no tab target off the tabs.
    #[test]
    fn the_camera_tabs_and_boards_take_their_taps() {
        use crate::feng::rest_check::{fonts_and_strings, package};
        use crate::pad_bindings::{CTRL_CIRCLE, CTRL_CROSS};
        use crate::photo_shoot::{self as shoot, Camera, Mode, SetupPick};
        let Some((fonts, strings)) = fonts_and_strings() else {
            return;
        };
        let Some(screen) = package("GLOBAL/InGameCommon.bun", shoot::PREVIEW_PACKAGE) else {
            return;
        };
        let art = shoot::Art {
            mast: None,
            extra: None,
            ms: 0.0,
        };
        let draw = |camera: &Camera| {
            shoot::preview_touch(&screen, camera);
            let changes = shoot::preview_changes(&screen, camera, art, 0.0, 0.0, &strings);
            capture(
                &screen,
                &crate::feng::quads(&screen, &changes, &fonts, &strings),
            );
            take_frame()
        };
        let camera = Camera::new(SetupPick::default());
        let drawn = draw(&camera);
        assert_eq!(drawn.len(), 2, "{drawn:?}");
        let tabs = &drawn[0];
        assert_eq!(
            (tabs.selected, tabs.axis),
            (shoot::TAKE_PICTURE, Axis::Down)
        );
        assert_eq!(tabs.targets.len(), 4);
        for pair in tabs.targets.windows(2) {
            assert!(pair[0].0[3] <= pair[1].0[1], "{:?}", tabs.targets);
        }
        let (tap_on, walk) = tap(&drawn, centre(tabs.targets[0].0)).unwrap();
        assert_eq!(
            tap_on,
            Tap::Row {
                index: shoot::CONTROL_CAR,
                accept: true
            }
        );
        assert_eq!(walk, vec![Step::Up, Step::Up, Step::Up, Step::Accept]);
        // Select, the bottom board, is the Accept.
        let boards = &drawn[1];
        assert!(!boards.targets.is_empty());
        assert!(boards
            .targets
            .iter()
            .all(|&(_, tap)| tap == Tap::Key(CTRL_CROSS)));
        // Driving: the tabs take no tap, the board is Back.
        let driving = Camera {
            mode: Mode::ControlCar,
            ..camera
        };
        let drawn = draw(&driving);
        assert_eq!(drawn.len(), 1, "{drawn:?}");
        assert!(drawn[0]
            .targets
            .iter()
            .all(|&(_, tap)| tap == Tap::Key(CTRL_CIRCLE)));
    }

    /// The status screen's arrows: the Master's next page Right and none
    /// for the previous on the first page; the Career page's down arrow
    /// Down and none up at the top.
    #[test]
    fn the_status_arrows_take_their_taps() {
        use crate::feng::rest_check::{fonts_and_strings, package};
        use crate::pad_bindings::{CTRL_DOWN, CTRL_RIGHT};
        use crate::status_screen::{self as status, Row};
        let Some((fonts, strings)) = fonts_and_strings() else {
            return;
        };
        let (Some(master), Some(career)) = (
            package("GLOBAL/GLOBALB.BUN", status::MASTER),
            package("GLOBAL/GLOBALB.BUN", status::CAREER),
        ) else {
            return;
        };
        let rows: Vec<Row> = (0..12)
            .map(|k| Row {
                key: 0,
                label: Some(format!("row {k}")),
                value: None,
                heading: false,
            })
            .collect();
        status::lay_out_touch(&master, Some(&career));
        let changes = status::master_changes("Overall", 0, 3);
        capture(
            &master,
            &crate::feng::quads(&master, &changes, &fonts, &strings),
        );
        let changes = status::career_changes(&rows, 0, &|_| String::new());
        capture(
            &career,
            &crate::feng::quads(&career, &changes, &fonts, &strings),
        );
        let drawn = take_frame();
        assert_eq!(drawn.len(), 2, "{drawn:?}");
        let keys = |rows: &Rows| -> Vec<Tap> { rows.targets.iter().map(|&(_, tap)| tap).collect() };
        assert_eq!(keys(&drawn[0]), vec![Tap::Key(CTRL_RIGHT)]);
        assert_eq!(keys(&drawn[1]), vec![Tap::Key(CTRL_DOWN)]);
    }

    /// A question over a screen takes every tap: the rows drawn under it
    /// are gone, whether or not it lays out any of its own.
    #[test]
    fn a_question_blocks_the_screen_under_it() {
        use crate::feng::rest_check::{fonts_and_strings, package};
        use crate::feng::{icon_screen, IconRow};
        let Some((fonts, strings)) = fonts_and_strings() else {
            return;
        };
        let bundle = "FRONTEND/FrontB.lzc";
        let main = package(bundle, "UI_Main.fng").expect("the main menu");
        let dialog = package(bundle, "GenericDialog_SMALL.fng").expect("the question");
        let _ = take_frame();
        let icons: Vec<IconRow> = (0..3)
            .map(|k| IconRow {
                icon: k,
                label: format!("{k}"),
            })
            .collect();
        let changes = icon_screen(&main, &icons, 0, 0.0, None, 0.0);
        capture(
            &main,
            &crate::feng::quads(&main, &changes, &fonts, &strings),
        );
        let under = FRAME.with(|frame| frame.borrow().clone());
        assert!(
            under.iter().any(|rows| !rows.targets.is_empty()),
            "{under:?}"
        );
        capture(
            &dialog,
            &crate::feng::quads(&dialog, &crate::feng::Changes::default(), &fonts, &strings),
        );
        assert_eq!(take_frame(), Vec::new());
    }

    /// The notices' box: on the panel at any length, about its middle, a tap
    /// in it on it and one above it not.
    #[test]
    fn a_notice_is_tapped_in_its_box() {
        for lines in 1..=21 {
            let rect = notice_box(lines);
            assert!(rect[1] >= 8.0 && rect[3] <= 536.0, "{lines}: {rect:?}");
            assert!(inside(rect, [480.0, 272.0]), "{lines}: {rect:?}");
            assert!(!inside(rect, [480.0, rect[1] - 1.0]));
            assert!(!inside(rect, [10.0, 272.0]));
        }
    }
}
