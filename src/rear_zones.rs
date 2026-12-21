//! The rear touchpad's zones (ours, the Author's request of 2026-12-13:
//! "configure rear touch ... two zones that we can change the shape of so
//! that the touch is only susceptible to those regions we choose, the rest
//! is kinda ignored"; four as well, 2026-12-17). The original has no rear
//! panel.
//!
//! - **Two or four inputs** ([`Split`]): the rear pad is not one input but
//!   `RearZone1` to `RearZone4` (`pad_bindings::Input`), each pressed while a
//!   finger is inside its zone; split two ways only the first two are. A
//!   finger outside every zone presses nothing, so a grip resting on the
//!   back is ignored wherever no zone reaches.
//! - **The shape**: each zone a rectangle on the pad, its edges in
//!   thousandths of the pad's width and height from its top left as seen
//!   from the front (the panel reports the rear that way round), at least
//!   [`MIN_SIZE`] each way. Two ways, zone 1 the left, Shift Down's, zone 2
//!   the right, Shift Up's (the Author's ruling of 2026-12-13), their
//!   defaults the shapes the Author gave them on the device, the grips'
//!   edges left out ([`DEFAULT`], 2026-12-17: "the current size of the 2way
//!   split should be default, not the binding on them"). Four ways, the
//!   quarters of the same area ([`DEFAULT_FOUR`]): 1 and 2 the upper left
//!   and right, 3 and 4 the lower, the last two bound to nothing. Each
//!   split keeps its own shapes. The front touch is left a touch screen.
//! - **An overlap** presses the zone whose middle is nearer the finger,
//!   never two, so a shift cannot fire with its opposite.
//! - **Edited** on the Controls screen's Rear Touch page
//!   (`controls_menu`): a drag on the picture moves a zone or its edges,
//!   the pad moves or sizes the one picked, the live fingers drawn.
//!
//! Kept with the bindings (`Bindings::rear_zones`), written to the
//! settings file as `bind.rear_zone1=0,0,500,1000` when off the default.

/// The pad's whole width or height, in a zone's units.
pub const FULL: u16 = 1000;
/// A zone's least width and height.
pub const MIN_SIZE: u16 = 100;
/// A press of the pad moves an edge or the zone this far.
pub const STEP: u16 = 25;

/// One zone: left, top, right and bottom, thousandths of the pad.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Zone {
    pub left: u16,
    pub top: u16,
    pub right: u16,
    pub bottom: u16,
}

/// The most zones, split four ways.
pub const ZONES: usize = 4;

/// Two ways: zone 1 the left, zone 2 the right, as the Author shaped them
/// on the device (run 0381's settings), the outer 15 % and 17.5 % where the
/// hands hold the Vita left out.
pub const DEFAULT: [Zone; 2] = [Zone::new(150, 0, 500, FULL), Zone::new(500, 0, 825, FULL)];

/// Four ways: [`DEFAULT`]'s halves each cut in two, 1 and 2 the upper left
/// and right, 3 and 4 the lower left and right.
pub const DEFAULT_FOUR: [Zone; 4] = [
    Zone::new(150, 0, 500, 500),
    Zone::new(500, 0, 825, 500),
    Zone::new(150, 500, 500, FULL),
    Zone::new(500, 500, 825, FULL),
];

/// How many zones the pad is split into.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Split {
    #[default]
    Two,
    Four,
}

impl Split {
    pub fn count(self) -> usize {
        match self {
            Split::Two => 2,
            Split::Four => 4,
        }
    }

    /// Its shapes at their defaults.
    pub fn defaults(self) -> &'static [Zone] {
        match self {
            Split::Two => &DEFAULT,
            Split::Four => &DEFAULT_FOUR,
        }
    }

    /// As the settings file writes it: `2` or `4`.
    pub fn log(self) -> &'static str {
        match self {
            Split::Two => "2",
            Split::Four => "4",
        }
    }

    pub fn from_log(text: &str) -> Option<Split> {
        match text.trim() {
            "2" => Some(Split::Two),
            "4" => Some(Split::Four),
            _ => None,
        }
    }

    /// The other one.
    pub fn other(self) -> Split {
        match self {
            Split::Two => Split::Four,
            Split::Four => Split::Two,
        }
    }
}

/// A zone's edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Left,
    Top,
    Right,
    Bottom,
}

impl Zone {
    pub const fn new(left: u16, top: u16, right: u16, bottom: u16) -> Zone {
        Zone {
            left,
            top,
            right,
            bottom,
        }
    }

    /// Left, top, right and bottom as fractions of the pad.
    pub fn fractions(self) -> [f32; 4] {
        [self.left, self.top, self.right, self.bottom].map(|v| f32::from(v) / f32::from(FULL))
    }

    pub fn middle(self) -> [f32; 2] {
        let [l, t, r, b] = self.fractions();
        [(l + r) / 2.0, (t + b) / 2.0]
    }

    /// Whether a point, fractions of the pad, is inside it, its edges
    /// included.
    pub fn contains(self, point: [f32; 2]) -> bool {
        let [l, t, r, b] = self.fractions();
        (l..=r).contains(&point[0]) && (t..=b).contains(&point[1])
    }

    /// Whether it is a zone the pad can hold: inside it, at least
    /// [`MIN_SIZE`] each way.
    pub fn valid(self) -> bool {
        self.right <= FULL
            && self.bottom <= FULL
            && self.right >= self.left + MIN_SIZE
            && self.bottom >= self.top + MIN_SIZE
    }

    /// As the settings file and the run log write it: `0,0,500,1000`.
    pub fn log(self) -> String {
        format!("{},{},{},{}", self.left, self.top, self.right, self.bottom)
    }

    /// The other way; a zone the pad cannot hold is refused.
    pub fn from_log(text: &str) -> Option<Zone> {
        let mut values = text.split(',').map(|part| part.trim().parse::<u16>().ok());
        let mut next = || values.next().flatten();
        let zone = Zone::new(next()?, next()?, next()?, next()?);
        (values.next().is_none() && zone.valid()).then_some(zone)
    }

    /// Moved by `dx` and `dy` thousandths, kept whole on the pad.
    pub fn moved(self, dx: i32, dy: i32) -> Zone {
        let shift = |low: u16, high: u16, d: i32| -> i32 {
            d.clamp(-i32::from(low), i32::from(FULL) - i32::from(high))
        };
        let (dx, dy) = (
            shift(self.left, self.right, dx),
            shift(self.top, self.bottom, dy),
        );
        let at = |v: u16, d: i32| (i32::from(v) + d) as u16;
        Zone::new(
            at(self.left, dx),
            at(self.top, dy),
            at(self.right, dx),
            at(self.bottom, dy),
        )
    }

    /// One edge moved by `d` thousandths, held on the pad and
    /// [`MIN_SIZE`] from the edge across.
    pub fn edge_moved(self, edge: Edge, d: i32) -> Zone {
        let (full, min) = (i32::from(FULL), i32::from(MIN_SIZE));
        let mut zone = self;
        match edge {
            Edge::Left => {
                zone.left = (i32::from(self.left) + d).clamp(0, i32::from(self.right) - min) as u16
            }
            Edge::Top => {
                zone.top = (i32::from(self.top) + d).clamp(0, i32::from(self.bottom) - min) as u16
            }
            Edge::Right => {
                zone.right =
                    (i32::from(self.right) + d).clamp(i32::from(self.left) + min, full) as u16
            }
            Edge::Bottom => {
                zone.bottom =
                    (i32::from(self.bottom) + d).clamp(i32::from(self.top) + min, full) as u16
            }
        }
        zone
    }

    /// Wider (`dx` > 0) or narrower, taller or shorter, by its right and
    /// bottom edges; at the pad's right or bottom, by its left or top.
    pub fn resized(self, dx: i32, dy: i32) -> Zone {
        let mut zone = self;
        if dx != 0 {
            zone = if dx > 0 && zone.right >= FULL {
                zone.edge_moved(Edge::Left, -dx)
            } else {
                zone.edge_moved(Edge::Right, dx)
            };
        }
        if dy != 0 {
            zone = if dy > 0 && zone.bottom >= FULL {
                zone.edge_moved(Edge::Top, -dy)
            } else {
                zone.edge_moved(Edge::Bottom, dy)
            };
        }
        zone
    }
}

/// A zone inside `rect` (left, top, right, bottom on the screen): the
/// figure's pad or the Rear Touch page's picture.
pub fn on(rect: [f32; 4], zone: Zone) -> [f32; 4] {
    let [l, t, r, b] = zone.fractions();
    let (w, h) = (rect[2] - rect[0], rect[3] - rect[1]);
    [
        rect[0] + l * w,
        rect[1] + t * h,
        rect[0] + r * w,
        rect[1] + b * h,
    ]
}

/// A point on the screen as fractions of `rect`'s pad, held to it.
pub fn off(rect: [f32; 4], point: [f32; 2]) -> [f32; 2] {
    [
        ((point[0] - rect[0]) / (rect[2] - rect[0])).clamp(0.0, 1.0),
        ((point[1] - rect[1]) / (rect[3] - rect[1])).clamp(0.0, 1.0),
    ]
}

/// The zone a finger at `point` (fractions of the pad) presses: the one it
/// is inside, in an overlap the one whose middle is nearer, the first on a
/// tie; none outside them all.
pub fn zone_at(zones: &[Zone], point: [f32; 2]) -> Option<usize> {
    let distance = |zone: Zone| {
        let [x, y] = zone.middle();
        (x - point[0]).powi(2) + (y - point[1]).powi(2)
    };
    let mut best: Option<(usize, f32)> = None;
    for (index, zone) in zones.iter().enumerate().take(ZONES) {
        if !zone.contains(point) {
            continue;
        }
        let d = distance(*zone);
        if best.is_none_or(|(_, nearest)| d < nearest) {
            best = Some((index, d));
        }
    }
    best.map(|(index, _)| index)
}

/// Which zones the fingers press; past the zones given, none.
pub fn pressed(zones: &[Zone], fingers: &[[f32; 2]]) -> [bool; ZONES] {
    let mut down = [false; ZONES];
    for &finger in fingers {
        if let Some(i) = zone_at(zones, finger) {
            down[i] = true;
        }
    }
    down
}

/// A touch panel's active area in its own units (`SceTouchPanelInfo`'s
/// `minAa` and `maxAa`), to take a report to fractions of the pad.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Panel {
    pub min: [i16; 2],
    pub max: [i16; 2],
}

/// The rear panel's area as a Vita 1000 reports it, should the system not
/// answer: 0 to 1919 across, 108 to 889 down.
pub const REAR_PANEL: Panel = Panel {
    min: [0, 108],
    max: [1919, 889],
};

impl Panel {
    /// A panel the system reported, if it is one: wider and taller than
    /// nothing.
    pub fn checked(self) -> Option<Panel> {
        (self.max[0] > self.min[0] && self.max[1] > self.min[1]).then_some(self)
    }

    /// A report's point as fractions of the pad, held to it.
    pub fn fraction(self, raw: [u16; 2]) -> [f32; 2] {
        [0, 1].map(|axis| {
            let (low, high) = (f32::from(self.min[axis]), f32::from(self.max[axis]));
            ((f32::from(raw[axis]) - low) / (high - low)).clamp(0.0, 1.0)
        })
    }
}

/// What a drag on the picture holds: a zone, and the edges it moves (none:
/// the whole zone), from where the finger went down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grab {
    pub zone: usize,
    pub edges: [bool; 4],
    start: Zone,
    from: [f32; 2],
}

impl Grab {
    /// The zone as it was when the finger went down.
    pub fn start(&self) -> Zone {
        self.start
    }

    /// Whether it moves the whole zone.
    pub fn moves(&self) -> bool {
        self.edges == [false; 4]
    }

    /// The zone with the finger at `to`, fractions of the pad.
    pub fn apply(&self, to: [f32; 2]) -> Zone {
        let full = f32::from(FULL);
        let dx = ((to[0] - self.from[0]) * full).round() as i32;
        let dy = ((to[1] - self.from[1]) * full).round() as i32;
        if self.moves() {
            return self.start.moved(dx, dy);
        }
        let mut zone = self.start;
        for (edge, on, d) in [
            (Edge::Left, self.edges[0], dx),
            (Edge::Top, self.edges[1], dy),
            (Edge::Right, self.edges[2], dx),
            (Edge::Bottom, self.edges[3], dy),
        ] {
            if on {
                zone = zone.edge_moved(edge, d);
            }
        }
        zone
    }
}

/// What a finger going down at `point` on the picture takes, fractions of
/// the pad: an edge within `reach` (fractions of the pad across and down)
/// moved by itself, a corner's two edges together, `first`'s zone's before
/// the other's; else, inside a zone, the whole of it, `first`'s where they
/// overlap; nothing elsewhere. An edge comes before an inside, so the edge
/// of a zone under another stays in reach.
pub fn grab(zones: &[Zone], first: usize, point: [f32; 2], reach: [f32; 2]) -> Option<Grab> {
    let [px, py] = point;
    let count = zones.len().min(ZONES);
    if count == 0 {
        return None;
    }
    let first = first.min(count - 1);
    let order: Vec<usize> = std::iter::once(first)
        .chain((0..count).filter(|&zone| zone != first))
        .collect();
    let take = |zone: usize, edges: [bool; 4]| Grab {
        zone,
        edges,
        start: zones[zone],
        from: point,
    };
    for &zone in &order {
        let [l, t, r, b] = zones[zone].fractions();
        let near = |edge: f32, p: f32, reach: f32| (edge - p).abs() <= reach;
        let across = (l - reach[0]..=r + reach[0]).contains(&px);
        let down = (t - reach[1]..=b + reach[1]).contains(&py);
        if !across || !down {
            continue;
        }
        // Of two edges both in reach (a thin zone), the nearer.
        let left = near(l, px, reach[0]) && (px - l).abs() <= (r - px).abs();
        let right = near(r, px, reach[0]) && !left;
        let top = near(t, py, reach[1]) && (py - t).abs() <= (b - py).abs();
        let bottom = near(b, py, reach[1]) && !top;
        let edges = [left, top, right, bottom];
        if edges != [false; 4] {
            return Some(take(zone, edges));
        }
    }
    order
        .into_iter()
        .find(|&zone| zones[zone].contains(point))
        .map(|zone| take(zone, [false; 4]))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The HALVES of the pad, as the defaults were until 2026-12-17.
    const HALVES: [Zone; 2] = [Zone::new(0, 0, 500, FULL), Zone::new(500, 0, FULL, FULL)];

    #[test]
    fn the_halves_split_the_pad() {
        assert!(HALVES.iter().all(|zone| zone.valid()));
        assert_eq!(zone_at(&HALVES, [0.2, 0.5]), Some(0));
        assert_eq!(zone_at(&HALVES, [0.8, 0.1]), Some(1));
        // On the shared edge, the first.
        assert_eq!(zone_at(&HALVES, [0.5, 0.5]), Some(0));
        assert_eq!(
            pressed(&HALVES, &[[0.1, 0.1], [0.9, 0.9]]),
            [true, true, false, false]
        );
        assert_eq!(pressed(&HALVES, &[]), [false; ZONES]);
    }

    /// Two ways, the grips' edges press nothing; four ways, each quarter
    /// of the same area its own zone.
    #[test]
    fn the_defaults_leave_the_grips_out_and_split_four_ways() {
        assert!(DEFAULT.iter().chain(&DEFAULT_FOUR).all(|zone| zone.valid()));
        assert_eq!(zone_at(&DEFAULT, [0.1, 0.5]), None);
        assert_eq!(zone_at(&DEFAULT, [0.9, 0.5]), None);
        assert_eq!(zone_at(&DEFAULT, [0.3, 0.5]), Some(0));
        assert_eq!(zone_at(&DEFAULT, [0.7, 0.5]), Some(1));
        for (point, zone) in [
            ([0.3, 0.2], 0),
            ([0.7, 0.2], 1),
            ([0.3, 0.8], 2),
            ([0.7, 0.8], 3),
            // The shared corner: the nearest middle's, the narrower right.
            ([0.5, 0.5], 1),
        ] {
            assert_eq!(zone_at(&DEFAULT_FOUR, point), Some(zone), "{point:?}");
        }
        assert_eq!(
            pressed(&DEFAULT_FOUR, &[[0.3, 0.8], [0.7, 0.2]]),
            [false, true, true, false]
        );
        // Each four-way zone lies inside a two-way one.
        for (index, quarter) in DEFAULT_FOUR.iter().enumerate() {
            let half = DEFAULT[index % 2];
            assert!(quarter.left >= half.left && quarter.right <= half.right);
        }
        for split in [Split::Two, Split::Four] {
            assert_eq!(split.defaults().len(), split.count());
            assert_eq!(Split::from_log(split.log()), Some(split));
            assert_eq!(split.other().other(), split);
        }
        assert_eq!(Split::from_log("3"), None);
        // A drag on the picture reaches every one of the four.
        let reach = [0.04, 0.08];
        let lower = grab(&DEFAULT_FOUR, 0, [0.7, 0.8], reach).unwrap();
        assert_eq!((lower.zone, lower.moves()), (3, true));
    }

    #[test]
    fn outside_both_zones_presses_nothing() {
        let zones = [Zone::new(0, 0, 300, 400), Zone::new(700, 0, FULL, 400)];
        assert_eq!(zone_at(&zones, [0.5, 0.2]), None);
        assert_eq!(zone_at(&zones, [0.1, 0.8]), None);
        assert_eq!(pressed(&zones, &[[0.5, 0.9], [0.9, 0.7]]), [false; ZONES]);
        assert_eq!(
            pressed(&zones, &[[0.5, 0.9], [0.9, 0.3]]),
            [false, true, false, false]
        );
    }

    #[test]
    fn an_overlap_presses_the_nearer_zone_only() {
        let zones = [Zone::new(0, 0, 600, FULL), Zone::new(400, 0, FULL, FULL)];
        assert_eq!(zone_at(&zones, [0.45, 0.5]), Some(0));
        assert_eq!(zone_at(&zones, [0.55, 0.5]), Some(1));
        assert_eq!(pressed(&zones, &[[0.55, 0.5]]), [false, true, false, false]);
    }

    #[test]
    fn a_zone_round_trips_and_a_bad_one_is_refused() {
        for zone in DEFAULT {
            assert_eq!(Zone::from_log(&zone.log()), Some(zone));
        }
        assert_eq!(
            Zone::from_log("100,200,900,800"),
            Some(Zone::new(100, 200, 900, 800))
        );
        for bad in [
            "",
            "0,0,500",
            "0,0,500,1000,1",
            "500,0,0,1000",
            "0,0,50,1000",
            "0,0,500,1001",
            "a,0,500,1000",
            "-1,0,500,1000",
        ] {
            assert_eq!(Zone::from_log(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn moves_and_edges_stay_on_the_pad() {
        let zone = Zone::new(100, 100, 400, 600);
        assert_eq!(zone.moved(50, -50), Zone::new(150, 50, 450, 550));
        assert_eq!(zone.moved(-500, 900), Zone::new(0, 500, 300, FULL));
        assert_eq!(
            zone.edge_moved(Edge::Left, 1000),
            Zone::new(300, 100, 400, 600)
        );
        assert_eq!(
            zone.edge_moved(Edge::Right, 1000),
            Zone::new(100, 100, FULL, 600)
        );
        assert_eq!(
            zone.edge_moved(Edge::Top, -500),
            Zone::new(100, 0, 400, 600)
        );
        assert_eq!(
            zone.edge_moved(Edge::Bottom, -900),
            Zone::new(100, 100, 400, 200)
        );
        // At the pad's right and bottom, growing takes the left and top.
        let full = Zone::new(500, 0, FULL, FULL);
        assert_eq!(full.resized(25, 25), Zone::new(475, 0, FULL, FULL));
        assert_eq!(full.resized(-25, -25), Zone::new(500, 0, 975, 975));
        assert!([zone, full].iter().all(|zone| zone.valid()));
    }

    #[test]
    fn a_drag_takes_an_edge_a_corner_or_the_zone() {
        let zones = HALVES;
        let reach = [0.04, 0.08];
        // Inside: the whole zone, moved and held on the pad.
        let inside = grab(&zones, 0, [0.25, 0.5], reach).unwrap();
        assert!(inside.moves());
        assert_eq!(inside.zone, 0);
        assert_eq!(inside.apply([0.35, 0.5]), Zone::new(100, 0, 600, FULL));
        assert_eq!(inside.apply([0.0, 0.5]), Zone::new(0, 0, 500, FULL));
        // The left zone's right edge, the picked zone's before the other's.
        let edge = grab(&zones, 0, [0.49, 0.5], reach).unwrap();
        assert_eq!((edge.zone, edge.edges), (0, [false, false, true, false]));
        assert_eq!(edge.apply([0.29, 0.5]), Zone::new(0, 0, 300, FULL));
        let other = grab(&zones, 1, [0.51, 0.5], reach).unwrap();
        assert_eq!((other.zone, other.edges), (1, [true, false, false, false]));
        // A corner, two edges; held MIN_SIZE apart.
        let corner = grab(&zones, 1, [0.98, 0.97], reach).unwrap();
        assert_eq!((corner.zone, corner.edges), (1, [false, false, true, true]));
        assert_eq!(corner.apply([0.70, 0.40]), Zone::new(500, 0, 720, 430));
        assert_eq!(corner.apply([0.0, 0.0]), Zone::new(500, 0, 600, 100));
        // An edge inside the other zone, picked or not, is the edge's.
        let over = [Zone::new(0, 0, 475, FULL), Zone::new(250, 0, 750, FULL)];
        let under = grab(&over, 1, [0.474, 0.5], reach).unwrap();
        assert_eq!((under.zone, under.edges), (0, [false, false, true, false]));
        let inside = grab(&over, 1, [0.35, 0.5], reach).unwrap();
        assert_eq!((inside.zone, inside.moves()), (1, true));
        // Off both zones: nothing.
        let apart = [Zone::new(0, 0, 300, 300), Zone::new(700, 700, FULL, FULL)];
        assert_eq!(grab(&apart, 0, [0.5, 0.5], reach), None);
    }

    #[test]
    fn a_report_reads_as_a_fraction_of_the_pad() {
        assert_eq!(REAR_PANEL.fraction([0, 108]), [0.0, 0.0]);
        assert_eq!(REAR_PANEL.fraction([1919, 889]), [1.0, 1.0]);
        assert_eq!(REAR_PANEL.fraction([1919, 0]), [1.0, 0.0]);
        let [x, y] = REAR_PANEL.fraction([960, 498]);
        assert!((x - 0.5).abs() < 0.001 && (y - 0.5).abs() < 0.001);
        assert_eq!(
            Panel {
                min: [0, 0],
                max: [0, 10]
            }
            .checked(),
            None
        );
        assert_eq!(REAR_PANEL.checked(), Some(REAR_PANEL));
    }
}
