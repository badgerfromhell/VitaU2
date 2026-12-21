//! The authored Controls screen's Vita (ours, the Author's request of
//! 2026-12-11): a flat outline, the front large and the rear small above
//! it, on the Vita's 960x544 screen, with each control's anchor and the
//! way its callout's leader takes to it. Nothing here is game content: the
//! original has no Vita.
//!
//! Drawn to be read (the Author's mark after v87, run 0362: "Controller
//! images might need more heft to them and some rearranging as to not
//! cross their lines confusing which button it is"):
//!
//! - **Heft**: the outlines [`FRONT_LINE`] and [`REAR_LINE`] pixels wide,
//!   the leaders [`LEADER_LINE`], as triangles ([`stroke`]), where they were
//!   one-pixel lines.
//! - **No leader crosses another or passes over another control.** Each
//!   control's leader leaves its column at a waypoint on one line
//!   ([`LEFT_WAY`], [`RIGHT_WAY`]) at the height its way into the figure
//!   needs ([`Spot::route`]), so a column's labels stacked in the order of
//!   those heights ([`LEFT_COLUMN`], [`RIGHT_COLUMN`]) never cross on the
//!   way in; inside, each takes its own channel: the D-pad's Up from above,
//!   Left straight in, Down from below, Right under it and up the gap by the
//!   screen; the face buttons the same way round; L and R onto their
//!   shoulders from above; SELECT and START from labels under the body; the
//!   front touch's label on the screen it names, the rear's beside the
//!   rear. The host tests hold every way clear of every other control.
//! - The figure drawn a little narrower than the Vita's screen in the
//!   middle (104 mm, not 110) and its sticks 3 mm lower, so those channels
//!   are wide enough to read; a drawing, not a measurement.
//!
//! The shapes are millimetres of a Vita 1000 (182 by 83.5) scaled to
//! [`FRONT_WIDTH`]; this module replaces `tools/controls-figure/
//! make_figure.py`'s generated table, whose figure it started from.

use std::sync::OnceLock;

pub const SCREEN: [f32; 2] = [960.0, 544.0];
/// The left bar's width, its six entries' baselines and Reset's.
pub const BAR: f32 = 176.0;
pub const BAR_ENTRIES: [f32; 6] = [92.0, 136.0, 180.0, 248.0, 292.0, 336.0];
pub const BAR_RESET_Y: f32 = 462.0;

/// The front's width and its body's top on the screen, the rear's width
/// and top.
pub const FRONT_WIDTH: f32 = 376.0;
pub const FRONT_TOP: f32 = 112.0;
pub const REAR_WIDTH: f32 = FRONT_WIDTH * 0.36;
pub const REAR_TOP: f32 = 14.0;
/// A Vita 1000's body, millimetres.
const BODY: [f32; 2] = [182.0, 83.5];
/// A shoulder button's band outside the body, pixels.
const SHOULDER: f32 = 7.0;

/// The lines' widths, pixels.
pub const FRONT_LINE: f32 = 3.0;
pub const REAR_LINE: f32 = 2.0;
pub const LEADER_LINE: f32 = 2.0;
pub const FOCUS_LINE: f32 = 3.0;
/// The dot a leader ends on, its radius.
pub const DOT: f32 = 3.0;

/// The two columns' waypoints' line, millimetres from the body's left.
const LEFT_WAY_MM: f32 = 8.0;
const RIGHT_WAY_MM: f32 = BODY[0] - LEFT_WAY_MM;
/// The labels' middle under the body (SELECT's and START's), millimetres.
const BELOW_MM: f32 = 92.5;

/// The figure's centre line, the rows' and the prompt's.
pub fn centre_x() -> f32 {
    BAR + (SCREEN[0] - BAR) / 2.0
}

/// Where a control's label sits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// The left column, its text ending short of the figure.
    Left,
    /// The right column, its text starting past it.
    Right,
    /// Under the body, SELECT's ending left of its leader, START's
    /// starting right of its own.
    Below,
    /// On the front's screen, the touch panel it names.
    Inside,
    /// Right of the rear: its zone 2's.
    Rear,
    /// Left of the rear: its zone 1's, ending short of it.
    RearLeft,
}

/// One control on the figure.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Spot {
    L,
    R,
    Up,
    Down,
    Left,
    Right,
    LeftStick,
    RightStick,
    Triangle,
    Circle,
    Cross,
    Square,
    Select,
    Start,
    FrontTouch,
    /// The rear touchpad's zones (`rear_zones`).
    RearZone1,
    RearZone2,
}

/// The left column from the top, in the order of their ways' heights.
pub const LEFT_COLUMN: [Spot; 6] = [
    Spot::L,
    Spot::Up,
    Spot::Left,
    Spot::Down,
    Spot::Right,
    Spot::LeftStick,
];
/// The right column the same way.
pub const RIGHT_COLUMN: [Spot; 6] = [
    Spot::R,
    Spot::Triangle,
    Spot::Circle,
    Spot::Cross,
    Spot::Square,
    Spot::RightStick,
];

impl Spot {
    /// Every control with a label: the left column from the top, the
    /// right, the two under the body, then the front touch and the rear
    /// pad's two zones.
    pub const ALL: [Spot; 17] = [
        Spot::L,
        Spot::Up,
        Spot::Left,
        Spot::Down,
        Spot::Right,
        Spot::LeftStick,
        Spot::R,
        Spot::Triangle,
        Spot::Circle,
        Spot::Cross,
        Spot::Square,
        Spot::RightStick,
        Spot::Select,
        Spot::Start,
        Spot::FrontTouch,
        Spot::RearZone1,
        Spot::RearZone2,
    ];

    /// The bindable input it is, `None` for the sticks and START.
    pub fn input(self) -> Option<crate::pad_bindings::Input> {
        use crate::pad_bindings::Input;
        Some(match self {
            Spot::L => Input::L,
            Spot::R => Input::R,
            Spot::Up => Input::Up,
            Spot::Down => Input::Down,
            Spot::Left => Input::Left,
            Spot::Right => Input::Right,
            Spot::Triangle => Input::Triangle,
            Spot::Circle => Input::Circle,
            Spot::Cross => Input::Cross,
            Spot::Square => Input::Square,
            Spot::Select => Input::Select,
            Spot::FrontTouch => Input::FrontTouch,
            Spot::RearZone1 => Input::RearZone1,
            Spot::RearZone2 => Input::RearZone2,
            Spot::LeftStick | Spot::RightStick | Spot::Start => return None,
        })
    }

    pub fn place(self) -> Place {
        match self {
            _ if LEFT_COLUMN.contains(&self) => Place::Left,
            _ if RIGHT_COLUMN.contains(&self) => Place::Right,
            Spot::Select | Spot::Start => Place::Below,
            Spot::FrontTouch => Place::Inside,
            Spot::RearZone1 => Place::RearLeft,
            _ => Place::Rear,
        }
    }

    /// The point its leader ends on (the screen's middle for the front
    /// touch, which has none).
    pub fn anchor(self) -> [f32; 2] {
        figure().anchor(self)
    }

    /// Its leader's way from where its label's own part ends to its anchor:
    /// for a column's, from its waypoint on [`LEFT_WAY`] or [`RIGHT_WAY`];
    /// for SELECT and START, from under the button; for a rear zone, the
    /// anchor alone, its zone's outer edge at the defaults
    /// ([`rear_zone_anchor`] where they are moved); nothing for the front
    /// touch.
    pub fn route(self) -> Vec<[f32; 2]> {
        figure().route(self)
    }
}

/// The columns' waypoints' lines on the screen.
pub fn left_way() -> f32 {
    front_view().x(LEFT_WAY_MM)
}

pub fn right_way() -> f32 {
    front_view().x(RIGHT_WAY_MM)
}

/// The left column's text ends here, the right column's starts here; their
/// outer edges.
pub fn left_text_right() -> f32 {
    front_view().x0 - 16.0
}

pub fn right_text_left() -> f32 {
    front_view().x0 + FRONT_WIDTH + 16.0
}

pub const LEFT_TEXT_LEFT: f32 = BAR + 6.0;
pub const RIGHT_TEXT_RIGHT: f32 = SCREEN[0] - 6.0;
/// The columns' labels stay under this, clear of the rear's.
pub const COLUMN_TOP: f32 = 84.0;

/// SELECT's and START's labels' middle line.
pub fn below_middle() -> f32 {
    front_view().y(BELOW_MM)
}

/// The front's body, left, top, right, bottom.
pub fn front_body() -> [f32; 4] {
    let view = front_view();
    [view.x0, view.y0, view.x(BODY[0]), view.y(BODY[1])]
}

/// The front's screen, the front touch panel, left, top, right, bottom.
pub fn front_screen() -> [f32; 4] {
    figure().screen
}

/// The rear's right end, where zone 2's label starts beyond, and its
/// middle.
pub fn rear_label_at() -> [f32; 2] {
    let view = rear_view();
    [view.x(BODY[0]) + 30.0, view.y(BODY[1] / 2.0)]
}

/// The rear's left end, where zone 1's label ends short of, and its
/// middle.
pub fn rear_label_left_at() -> [f32; 2] {
    let view = rear_view();
    [view.x(0.0) - 30.0, view.y(BODY[1] / 2.0)]
}

/// The rear touchpad drawn on the figure: left, top, right, bottom.
pub fn rear_pad() -> [f32; 4] {
    figure().rear_pad
}

/// Where a rear zone's leader ends on the figure: zone 1's left edge's
/// middle, zone 2's right edge's, so each comes in from its own side.
pub fn rear_zone_anchor(index: usize, zone: crate::rear_zones::Zone) -> [f32; 2] {
    zone_anchor(rear_pad(), index, zone)
}

fn zone_anchor(pad: [f32; 4], index: usize, zone: crate::rear_zones::Zone) -> [f32; 2] {
    let [l, t, r, b] = crate::rear_zones::on(pad, zone);
    [if index == 0 { l } else { r }, (t + b) / 2.0]
}

/// Millimetres of one view to the screen.
#[derive(Clone, Copy)]
struct View {
    x0: f32,
    y0: f32,
    f: f32,
}

impl View {
    fn x(&self, mm: f32) -> f32 {
        self.x0 + mm * self.f
    }

    fn y(&self, mm: f32) -> f32 {
        self.y0 + mm * self.f
    }

    fn at(&self, mm: [f32; 2]) -> [f32; 2] {
        [self.x(mm[0]), self.y(mm[1])]
    }

    fn len(&self, mm: f32) -> f32 {
        mm * self.f
    }
}

fn front_view() -> View {
    View {
        x0: centre_x() - FRONT_WIDTH / 2.0,
        y0: FRONT_TOP,
        f: FRONT_WIDTH / BODY[0],
    }
}

fn rear_view() -> View {
    View {
        x0: centre_x() - REAR_WIDTH / 2.0,
        y0: REAR_TOP,
        f: REAR_WIDTH / BODY[0],
    }
}

/// The whole figure, built once.
pub struct Figure {
    pub front: Vec<Vec<[f32; 2]>>,
    pub rear: Vec<Vec<[f32; 2]>>,
    pub screen: [f32; 4],
    /// The rear touchpad's outline: left, top, right, bottom.
    pub rear_pad: [f32; 4],
    anchors: Vec<(Spot, [f32; 2])>,
    routes: Vec<(Spot, Vec<[f32; 2]>)>,
    /// Each control's drawn outline and the controls it belongs to: what
    /// a leader keeps clear of.
    pub shapes: Vec<(Vec<Spot>, Vec<[f32; 2]>)>,
}

impl Figure {
    fn anchor(&self, spot: Spot) -> [f32; 2] {
        self.anchors
            .iter()
            .find(|(each, _)| *each == spot)
            .map_or([0.0; 2], |&(_, at)| at)
    }

    fn route(&self, spot: Spot) -> Vec<[f32; 2]> {
        self.routes
            .iter()
            .find(|(each, _)| *each == spot)
            .map(|(_, way)| way.clone())
            .unwrap_or_default()
    }
}

pub fn figure() -> &'static Figure {
    static FIGURE: OnceLock<Figure> = OnceLock::new();
    FIGURE.get_or_init(build)
}

/// Points on a circle from `a0` to `a1` degrees (y down: 270 is up).
fn arc(c: [f32; 2], r: f32, a0: f32, a1: f32, step: f32) -> Vec<[f32; 2]> {
    let n = (((a1 - a0).abs() / step) as usize + 1).max(2);
    (0..n)
        .map(|i| {
            let a = (a0 + (a1 - a0) * i as f32 / (n - 1) as f32).to_radians();
            [c[0] + r * a.cos(), c[1] + r * a.sin()]
        })
        .collect()
}

fn closed(mut points: Vec<[f32; 2]>) -> Vec<[f32; 2]> {
    if let Some(&first) = points.first() {
        points.push(first);
    }
    points
}

fn stadium(x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<[f32; 2]> {
    let r = (y1 - y0) / 2.0;
    let cy = y0 + r;
    let mut points = arc([x0 + r, cy], r, 90.0, 270.0, 6.0);
    points.extend(arc([x1 - r, cy], r, 270.0, 450.0, 6.0));
    closed(points)
}

fn rrect(x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> Vec<[f32; 2]> {
    let mut points = arc([x1 - r, y0 + r], r, 270.0, 360.0, 15.0);
    points.extend(arc([x1 - r, y1 - r], r, 0.0, 90.0, 15.0));
    points.extend(arc([x0 + r, y1 - r], r, 90.0, 180.0, 15.0));
    points.extend(arc([x0 + r, y0 + r], r, 180.0, 270.0, 15.0));
    closed(points)
}

fn circle(c: [f32; 2], r: f32) -> Vec<[f32; 2]> {
    arc(c, r, 0.0, 360.0, 12.0)
}

fn oval(c: [f32; 2], w: f32, h: f32) -> Vec<[f32; 2]> {
    rrect(
        c[0] - w / 2.0,
        c[1] - h / 2.0,
        c[0] + w / 2.0,
        c[1] + h / 2.0,
        h / 2.0,
    )
}

fn plus(c: [f32; 2], arm: f32, half: f32) -> Vec<[f32; 2]> {
    let (a, b) = (arm, half);
    [
        (-b, -a),
        (b, -a),
        (b, -b),
        (a, -b),
        (a, b),
        (b, b),
        (b, a),
        (-b, a),
        (-b, b),
        (-a, b),
        (-a, -b),
        (-b, -b),
        (-b, -a),
    ]
    .iter()
    .map(|&(x, y)| [c[0] + x, c[1] + y])
    .collect()
}

/// A shoulder button: a band over the body's rounded end, `a0` to `a1`.
fn shoulder(c: [f32; 2], r: f32, a0: f32, a1: f32) -> Vec<[f32; 2]> {
    let mut points = vec![arc(c, r, a0, a0, 4.0)[0]];
    points.extend(arc(c, r + SHOULDER, a0, a1, 4.0));
    points.push(arc(c, r, a1, a1, 4.0)[0]);
    points
}

/// A body's outline and its two shoulders, and the shoulders' middles.
fn body(view: View) -> (Vec<Vec<[f32; 2]>>, [f32; 2], [f32; 2]) {
    let [x0, y0, x1, y1] = [view.x0, view.y0, view.x(BODY[0]), view.y(BODY[1])];
    let r = (y1 - y0) / 2.0;
    let cy = y0 + r;
    let (left, right) = ([x0 + r, cy], [x1 - r, cy]);
    let middle = |c: [f32; 2], a: f32| arc(c, r + SHOULDER / 2.0, a, a, 4.0)[0];
    (
        vec![
            stadium(x0, y0, x1, y1),
            shoulder(left, r, 240.0, 268.0),
            shoulder(right, r, 272.0, 300.0),
        ],
        middle(left, 254.0),
        middle(right, 286.0),
    )
}

fn build() -> Figure {
    let view = front_view();
    let (mut front, l, r) = body(view);
    let mut shapes: Vec<(Vec<Spot>, Vec<[f32; 2]>)> = vec![
        (vec![Spot::L], front[1].clone()),
        (vec![Spot::R], front[2].clone()),
    ];
    let mm = |x: f32, y: f32| view.at([x, y]);
    // The screen, the front touch panel.
    let screen = [view.x(39.0), view.y(10.75), view.x(143.0), view.y(72.75)];
    let screen_line = rrect(screen[0], screen[1], screen[2], screen[3], 4.0);
    front.push(screen_line.clone());
    shapes.push((vec![Spot::FrontTouch], screen_line));
    // The D-pad.
    let dpad = mm(19.0, 26.0);
    let (arm, half) = (view.len(9.0), view.len(3.4));
    let cross = plus(dpad, arm, half);
    front.push(cross.clone());
    shapes.push((vec![Spot::Up, Spot::Down, Spot::Left, Spot::Right], cross));
    // The sticks.
    let sticks = [
        (Spot::LeftStick, mm(24.0, 53.0)),
        (Spot::RightStick, mm(158.0, 53.0)),
    ];
    for (spot, at) in sticks {
        let ring = circle(at, view.len(7.5));
        front.push(ring.clone());
        front.push(circle(at, view.len(4.6)));
        shapes.push((vec![spot], ring));
    }
    // The face buttons and their marks.
    let face = mm(163.0, 26.0);
    let (off, br) = (view.len(8.2), view.len(3.5));
    let buttons = [
        (Spot::Triangle, [face[0], face[1] - off]),
        (Spot::Circle, [face[0] + off, face[1]]),
        (Spot::Cross, [face[0], face[1] + off]),
        (Spot::Square, [face[0] - off, face[1]]),
    ];
    for (spot, at) in buttons {
        let ring = circle(at, br);
        front.push(ring.clone());
        shapes.push((vec![spot], ring));
    }
    let k = br * 0.55;
    let [t, c, x, s] = buttons.map(|(_, at)| at);
    front.push(vec![
        [t[0], t[1] - k],
        [t[0] + k * 0.95, t[1] + k * 0.6],
        [t[0] - k * 0.95, t[1] + k * 0.6],
        [t[0], t[1] - k],
    ]);
    front.push(circle(c, k * 0.85));
    front.push(vec![
        [x[0] - k * 0.75, x[1] - k * 0.75],
        [x[0] + k * 0.75, x[1] + k * 0.75],
    ]);
    front.push(vec![
        [x[0] - k * 0.75, x[1] + k * 0.75],
        [x[0] + k * 0.75, x[1] - k * 0.75],
    ]);
    front.push(rrect(
        s[0] - k * 0.7,
        s[1] - k * 0.7,
        s[0] + k * 0.7,
        s[1] + k * 0.7,
        0.5,
    ));
    // The PS button (the system's: drawn, never labelled), SELECT, START.
    let ps = oval(mm(20.0, 67.5), view.len(6.5), view.len(3.6));
    front.push(ps.clone());
    shapes.push((Vec::new(), ps));
    let select = mm(155.0, 67.5);
    let start = mm(165.0, 67.5);
    let (ow, oh) = (view.len(5.0), view.len(2.6));
    for (spot, at) in [(Spot::Select, select), (Spot::Start, start)] {
        let line = oval(at, ow, oh);
        front.push(line.clone());
        shapes.push((vec![spot], line));
    }

    // The rear: its body, the touch pad, the grips and the camera.
    let rear_view = rear_view();
    let (mut rear, _, _) = body(rear_view);
    let rc = rear_view.at([BODY[0] / 2.0, BODY[1] / 2.0]);
    let (pw, ph) = (rear_view.len(98.0), rear_view.len(52.0));
    let lift = rear_view.len(2.0);
    rear.push(rrect(
        rc[0] - pw / 2.0,
        rc[1] - ph / 2.0 - lift,
        rc[0] + pw / 2.0,
        rc[1] + ph / 2.0 - lift,
        3.0,
    ));
    for (gx, sign) in [
        (rear_view.x(30.0), -1.0),
        (rear_view.x(BODY[0] - 30.0), 1.0),
    ] {
        rear.push(
            (-7..=7)
                .map(|i| {
                    let a = (i as f32 * 10.0).to_radians();
                    [
                        gx + sign * rear_view.len(2.0) * a.sin().powi(2),
                        rc[1] + rear_view.len(22.0) * a.cos(),
                    ]
                })
                .collect(),
        );
    }
    rear.push(circle(
        [rc[0], rear_view.y(7.0)],
        rear_view.len(2.0).max(2.0),
    ));
    let rear_pad = [
        rc[0] - pw / 2.0,
        rc[1] - ph / 2.0 - lift,
        rc[0] + pw / 2.0,
        rc[1] + ph / 2.0 - lift,
    ];
    let zones = crate::rear_zones::DEFAULT;
    let rear_zones = [0, 1].map(|index| zone_anchor(rear_pad, index, zones[index]));

    // The anchors: a D-pad arm's 1.5 mm in from its tip, a button's or a
    // stick's middle, a shoulder's band's middle.
    let anchors = vec![
        (Spot::L, l),
        (Spot::R, r),
        (Spot::Up, mm(19.0, 18.5)),
        (Spot::Down, mm(19.0, 33.5)),
        (Spot::Left, mm(11.5, 26.0)),
        (Spot::Right, mm(26.5, 26.0)),
        (Spot::LeftStick, sticks[0].1),
        (Spot::RightStick, sticks[1].1),
        (Spot::Triangle, t),
        (Spot::Circle, c),
        (Spot::Cross, x),
        (Spot::Square, s),
        (Spot::Select, select),
        (Spot::Start, start),
        (
            Spot::FrontTouch,
            [(screen[0] + screen[2]) / 2.0, (screen[1] + screen[3]) / 2.0],
        ),
        (Spot::RearZone1, rear_zones[0]),
        (Spot::RearZone2, rear_zones[1]),
    ];
    let at = |spot: Spot| anchors.iter().find(|(s, _)| *s == spot).unwrap().1;
    let (lw, rw) = (LEFT_WAY_MM, RIGHT_WAY_MM);
    // The ways in, millimetres but for the anchors.
    let ways: Vec<(Spot, Vec<[f32; 2]>)> = vec![
        // Onto the shoulders from above, over their bands.
        (
            Spot::L,
            vec![
                mm(lw, -5.5),
                [at(Spot::L)[0] - view.len(2.0), view.y(-5.5)],
                at(Spot::L),
            ],
        ),
        (
            Spot::R,
            vec![
                mm(rw, -5.5),
                [at(Spot::R)[0] + view.len(2.0), view.y(-5.5)],
                at(Spot::R),
            ],
        ),
        // The D-pad: Up from above between the shoulder and the pad, Left
        // straight in, Down from below, Right under Down and up the gap
        // between the pad and the screen.
        (Spot::Up, vec![mm(lw, 11.3), mm(19.0, 11.3), at(Spot::Up)]),
        (Spot::Left, vec![mm(lw, 26.0), at(Spot::Left)]),
        (
            Spot::Down,
            vec![mm(lw, 38.5), mm(19.0, 38.5), at(Spot::Down)],
        ),
        (
            Spot::Right,
            vec![
                mm(lw, 42.0),
                mm(33.5, 42.0),
                mm(33.5, 26.0),
                at(Spot::Right),
            ],
        ),
        (Spot::LeftStick, vec![mm(lw, 53.0), at(Spot::LeftStick)]),
        // The face buttons the same way round: Square under Cross and up
        // the gap between the screen and it.
        (Spot::Triangle, vec![mm(rw, 10.0), [t[0], view.y(10.0)], t]),
        (Spot::Circle, vec![mm(rw, 26.0), c]),
        (Spot::Cross, vec![mm(rw, 38.6), x]),
        (
            Spot::Square,
            vec![mm(rw, 41.6), mm(147.15, 41.6), mm(147.15, 26.0), s],
        ),
        (Spot::RightStick, vec![mm(rw, 53.0), at(Spot::RightStick)]),
        // Down out of the body to their labels.
        (
            Spot::Select,
            vec![[select[0], select[1] + oh / 2.0], select],
        ),
        (Spot::Start, vec![[start[0], start[1] + oh / 2.0], start]),
        (Spot::RearZone1, vec![rear_zones[0]]),
        (Spot::RearZone2, vec![rear_zones[1]]),
    ];
    Figure {
        front,
        rear,
        screen,
        rear_pad,
        anchors,
        routes: ways,
        shapes,
    }
}

/// `points` as a line `width` pixels wide, as a triangle list: two
/// triangles a segment and a square at each joint between two.
pub fn stroke(points: &[[f32; 2]], width: f32, out: &mut Vec<[f32; 2]>) {
    let h = width / 2.0;
    for pair in points.windows(2) {
        let ([x0, y0], [x1, y1]) = (pair[0], pair[1]);
        let (dx, dy) = (x1 - x0, y1 - y0);
        let length = (dx * dx + dy * dy).sqrt();
        if length < 1e-4 {
            continue;
        }
        let (nx, ny) = (-dy / length * h, dx / length * h);
        let a = [x0 + nx, y0 + ny];
        let b = [x1 + nx, y1 + ny];
        let c = [x1 - nx, y1 - ny];
        let d = [x0 - nx, y0 - ny];
        out.extend_from_slice(&[a, b, c, a, c, d]);
    }
    for &[x, y] in points.iter().skip(1).take(points.len().saturating_sub(2)) {
        square([x, y], h, out);
    }
}

/// A square `2h` across about `c`, as two triangles.
fn square(c: [f32; 2], h: f32, out: &mut Vec<[f32; 2]>) {
    let [x, y] = c;
    out.extend_from_slice(&[
        [x - h, y - h],
        [x + h, y - h],
        [x + h, y + h],
        [x - h, y - h],
        [x + h, y + h],
        [x - h, y + h],
    ]);
}

/// A filled dot of radius `r` about `c`, as a fan of triangles.
pub fn dot(c: [f32; 2], r: f32, out: &mut Vec<[f32; 2]>) {
    let ring = arc(c, r, 0.0, 360.0, 45.0);
    for pair in ring.windows(2) {
        out.extend_from_slice(&[c, pair[0], pair[1]]);
    }
}

/// The least distance between two segments.
pub fn segment_distance(a: [[f32; 2]; 2], b: [[f32; 2]; 2]) -> f32 {
    if segments_cross(a, b) {
        return 0.0;
    }
    [
        point_distance(a[0], b),
        point_distance(a[1], b),
        point_distance(b[0], a),
        point_distance(b[1], a),
    ]
    .into_iter()
    .fold(f32::MAX, f32::min)
}

/// A point's least distance to a segment.
pub fn point_distance(p: [f32; 2], s: [[f32; 2]; 2]) -> f32 {
    let [[x0, y0], [x1, y1]] = s;
    let (dx, dy) = (x1 - x0, y1 - y0);
    let length = dx * dx + dy * dy;
    let t = if length < 1e-9 {
        0.0
    } else {
        (((p[0] - x0) * dx + (p[1] - y0) * dy) / length).clamp(0.0, 1.0)
    };
    let (qx, qy) = (x0 + t * dx, y0 + t * dy);
    ((p[0] - qx).powi(2) + (p[1] - qy).powi(2)).sqrt()
}

/// Whether two segments cross or touch.
pub fn segments_cross(a: [[f32; 2]; 2], b: [[f32; 2]; 2]) -> bool {
    let side = |p: [f32; 2], q: [f32; 2], r: [f32; 2]| {
        (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0])
    };
    let (d1, d2) = (side(b[0], b[1], a[0]), side(b[0], b[1], a[1]));
    let (d3, d4) = (side(a[0], a[1], b[0]), side(a[0], a[1], b[1]));
    if ((d1 > 0.0 && d2 < 0.0) || (d1 < 0.0 && d2 > 0.0))
        && ((d3 > 0.0 && d4 < 0.0) || (d3 < 0.0 && d4 > 0.0))
    {
        return true;
    }
    let on = |p: [f32; 2], s: [[f32; 2]; 2]| point_distance(p, s) < 1e-3;
    on(a[0], b) || on(a[1], b) || on(b[0], a) || on(b[1], a)
}

/// A polyline's segments.
pub fn segments(points: &[[f32; 2]]) -> impl Iterator<Item = [[f32; 2]; 2]> + '_ {
    points.windows(2).map(|pair| [pair[0], pair[1]])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A leader keeps this far from every control but its own.
    const CLEAR: f32 = 5.0;

    /// Every labelled control has its anchor and its way, on the screen
    /// right of the bar; a column's ways start on its line and in its
    /// order, top to bottom.
    #[test]
    fn every_control_has_its_anchor_and_way() {
        for spot in Spot::ALL {
            let anchor = spot.anchor();
            assert!(anchor[0] > BAR && anchor[0] < SCREEN[0], "{spot:?}");
            assert!(anchor[1] > 0.0 && anchor[1] < SCREEN[1], "{spot:?}");
            let way = spot.route();
            if spot != Spot::FrontTouch {
                assert_eq!(way.last(), Some(&anchor), "{spot:?}");
            }
        }
        for (column, line) in [(LEFT_COLUMN, left_way()), (RIGHT_COLUMN, right_way())] {
            let starts: Vec<[f32; 2]> = column.iter().map(|spot| spot.route()[0]).collect();
            assert!(starts.iter().all(|p| (p[0] - line).abs() < 1e-3));
            assert!(starts.windows(2).all(|w| w[0][1] < w[1][1]), "{starts:?}");
        }
        assert!(left_text_right() < left_way() && right_way() < right_text_left());
        assert_eq!(centre_x(), 568.0);
        let [x0, _, x1, y1] = front_body();
        assert!(x0 - LEFT_TEXT_LEFT > 180.0 && RIGHT_TEXT_RIGHT - x1 > 180.0);
        assert!(y1 < below_middle() - 10.0);
    }

    /// No two ways cross, and each keeps [`CLEAR`] pixels from every
    /// control but its own (the D-pad's four share the pad).
    #[test]
    fn no_way_crosses_another_or_another_control() {
        let figure = figure();
        for spot in Spot::ALL {
            let way = spot.route();
            for other in Spot::ALL.into_iter().filter(|&other| other != spot) {
                let theirs = other.route();
                for a in segments(&way) {
                    for b in segments(&theirs) {
                        assert!(!segments_cross(a, b), "{spot:?} crosses {other:?}");
                    }
                }
            }
            for (owners, shape) in &figure.shapes {
                if owners.contains(&spot) {
                    continue;
                }
                for a in segments(&way) {
                    for b in segments(shape) {
                        let gap = segment_distance(a, b);
                        assert!(
                            gap >= CLEAR,
                            "{spot:?}'s way {a:?} {gap} from {owners:?}'s {b:?}"
                        );
                    }
                }
            }
        }
    }

    /// The lines as triangles: two a segment and a square a joint; a dot a
    /// fan.
    #[test]
    fn lines_are_triangles_of_their_width() {
        let mut out = Vec::new();
        stroke(&[[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]], 2.0, &mut out);
        assert_eq!(out.len(), 18);
        assert!(out
            .iter()
            .all(|p| p[0] >= -1.0 - 1e-4 && p[0] <= 11.0 + 1e-4));
        let ys: Vec<f32> = out[..6].iter().map(|p| p[1]).collect();
        assert!(ys.iter().all(|y| (y.abs() - 1.0).abs() < 1e-4));
        let mut fan = Vec::new();
        dot([5.0, 5.0], DOT, &mut fan);
        assert_eq!(fan.len() % 3, 0);
        assert!(segments_cross(
            [[0.0, 0.0], [2.0, 2.0]],
            [[0.0, 2.0], [2.0, 0.0]]
        ));
        assert!(!segments_cross(
            [[0.0, 0.0], [2.0, 0.0]],
            [[0.0, 1.0], [2.0, 1.0]]
        ));
        assert!(
            (segment_distance([[0.0, 0.0], [2.0, 0.0]], [[0.0, 1.0], [2.0, 1.0]]) - 1.0).abs()
                < 1e-5
        );
    }
}
