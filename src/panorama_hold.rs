//! The panoramas and the far rows held and drawn as the original's
//! streamer holds and draws them (item 90, research note N5:
//! `tools/research-next/n5_handover_spec.json` and its packets
//! `n5_selection_spec.json` and `n5_memory_spec.json`).
//!
//! A panorama (`PAN_*`, Region G's `TRN_PANARAMA_*`) is a section of its
//! own whose row is past its letter's collision rows, `A99` (199) or `E95`
//! (595), each a directory record the streamer reads like any other. So is
//! a far row (`M42`, 1342: the City Core's towers; `C77`), whose objects
//! are world, not backdrop: every row from twice the offset
//! (`drivable_sections::is_far_row`) is held, ranked and drawn alike. The
//! cook gives each one a record of its own (`record_cook::cook_held`); this
//! module says which of them the runtime holds and which it draws. The
//! names keep the panoramas' word for both.
//!
//! **Held** (`0x5E5110`, `0x5DFF50`): the streamer's targets are the
//! request of the drivable section the car is in
//! ([`DrivableSections::requested`]: the lists of every member of its
//! group, or its own list), so a panorama is held while the car's section
//! asks for it, whichever world records are resident. Its read completes
//! straight into the world (`0x5DAB40`: a row that is no collision row is
//! integrated at once), and a section change rebuilds the targets and lets
//! go of what they no longer name (`0x5E7AF0`).
//!
//! **Drawn** (`0x5E96B0`, `0x5E99C0`): the camera's drivable section's own
//! list, in its order, each section drawn only when its tree is in; a
//! listed panorama that is not held draws nothing and nothing stands in for
//! it. A camera outside every section draws the loaded sections whose row
//! is under 10, never a panorama.
//!
//! **Dropped first** (`0x5D5EB0`): under memory pressure the streamer drops
//! the target of the highest rank, the first of equal ones. A letter's rows
//! from twice the offset rank 999, 1000 while not yet read in; X and Y rows
//! 1 or 2; every other row nothing, so the panoramas go before anything
//! else. A drop stands until the next section change (`0x5DAC50` restores
//! the odd phases' drops; the port has one phase).
//!
//! Ours: the car's section is taken where the car is, without `0x5E4F20`'s
//! look-ahead along a class C path zone, and the budget is the Vita's
//! ([`PanoramaHold::relieve`]), not the PC's arena.

use crate::drivable_sections::DrivableSections;

/// `0x5E99C0`'s cap on the sections drawn from one camera section.
pub const DRAW_CAPACITY: usize = 128;

/// A directory row's state, as `+0x0C` keeps it: what `0x5D5EB0` reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowState {
    /// 0: not read.
    Absent,
    /// 1 reserved, 2 reading.
    Reading,
    /// 3 cached, 4 integrated: in memory.
    Resident,
}

/// A section number's letter and row: 199 is letter 1 (A), row 99.
fn letter_row(section: i32) -> (i32, i32) {
    let letter = section / 100;
    (letter, section - letter * 100)
}

/// `0x5D5EB0`'s rank for one target row. `allow_ordinary` is its
/// argument: with 0 a letter's collision rows, from the offset to under
/// twice it, are never chosen.
pub fn pressure_rank(section: i32, state: RowState, offset: u16, allow_ordinary: bool) -> u32 {
    let offset = i32::from(offset);
    let (letter, row) = letter_row(section);
    let lettered = (1..=20).contains(&letter);
    if !allow_ordinary && lettered && row >= offset && row < 2 * offset {
        return 0;
    }
    let base = if letter == 24 || letter == 25 {
        if section == 2400 || section == 2500 {
            1
        } else {
            2
        }
    } else if lettered {
        if row >= 2 * offset {
            999
        } else {
            10
        }
    } else {
        return 0;
    };
    base + u32::from(state != RowState::Resident)
}

/// `0x5D5EB0`: the first target whose rank is strictly the greatest, none
/// when every rank is 0.
pub fn pressure_choice(
    targets: impl IntoIterator<Item = (i32, RowState)>,
    offset: u16,
    allow_ordinary: bool,
) -> Option<usize> {
    let mut best = 0;
    let mut chosen = None;
    for (index, (section, state)) in targets.into_iter().enumerate() {
        let rank = pressure_rank(section, state, offset, allow_ordinary);
        if rank > best {
            best = rank;
            chosen = Some(index);
        }
    }
    chosen
}

/// One panorama record the runtime may hold.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Panorama {
    /// Its directory record.
    pub record: usize,
    /// Its directory section number, 199 for `A99`.
    pub section: u16,
    /// The scenes its containers install: what a list names to draw it.
    pub scenes: Vec<u16>,
    pub state: RowState,
    /// What it takes once uploaded, 0 until it is.
    pub bytes: usize,
    /// Dropped under pressure since the last section change.
    pub dropped: bool,
}

/// What the runtime is to do for the hold; what to read in next is
/// [`PanoramaHold::next_load`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Let the record go: its visual, or the read in flight once it lands.
    Release(usize),
}

/// The panoramas a region holds, and which of them the car's section asks
/// for.
#[derive(Clone, Debug, Default)]
pub struct PanoramaHold {
    pub panoramas: Vec<Panorama>,
    /// The panoramas the car's section asks for, indices into
    /// [`Self::panoramas`] in the request's order.
    pub targets: Vec<usize>,
    /// The car's drivable section the targets were built for.
    pub car_section: Option<u16>,
    /// Whether a section has been observed yet.
    observed: bool,
}

impl PanoramaHold {
    /// The region's panorama records: each record, its section number and
    /// the scenes it installs.
    pub fn new(records: impl IntoIterator<Item = (usize, u16, Vec<u16>)>) -> Self {
        Self {
            panoramas: records
                .into_iter()
                .map(|(record, section, scenes)| Panorama {
                    record,
                    section,
                    scenes,
                    state: RowState::Absent,
                    bytes: 0,
                    dropped: false,
                })
                .collect(),
            ..Self::default()
        }
    }

    /// Whether `record` is one of the region's panoramas.
    pub fn holds(&self, record: usize) -> bool {
        self.panoramas
            .iter()
            .any(|panorama| panorama.record == record)
    }

    fn index_of(&self, record: usize) -> Option<usize> {
        self.panoramas
            .iter()
            .position(|panorama| panorama.record == record)
    }

    /// The panoramas `car_section`'s request names, in its order
    /// (`0x5E5110`): each the first time any scene of it is named.
    pub fn requested_by(&self, sections: &DrivableSections, car_section: u16) -> Vec<usize> {
        let mut out = Vec::new();
        for id in sections.requested(car_section) {
            for (index, panorama) in self.panoramas.iter().enumerate() {
                if !out.contains(&index)
                    && (panorama.section == id || panorama.scenes.contains(&id))
                {
                    out.push(index);
                }
            }
        }
        out
    }

    /// The car's drivable section this frame (`0x5E4F20` without its
    /// look-ahead). A change rebuilds the targets (`0x5E7AF0`): the drops
    /// are forgotten, and what the new request does not name is let go.
    /// Returns what to let go.
    pub fn observe(
        &mut self,
        sections: &DrivableSections,
        car_section: Option<u16>,
    ) -> Vec<Action> {
        if self.observed && car_section == self.car_section {
            return Vec::new();
        }
        self.observed = true;
        self.car_section = car_section;
        self.targets =
            car_section.map_or_else(Vec::new, |section| self.requested_by(sections, section));
        let mut actions = Vec::new();
        for (index, panorama) in self.panoramas.iter_mut().enumerate() {
            panorama.dropped = false;
            if !self.targets.contains(&index) && panorama.state != RowState::Absent {
                actions.push(Action::Release(panorama.record));
                panorama.state = RowState::Absent;
                panorama.bytes = 0;
            }
        }
        actions
    }

    /// The next panorama to read in: the first target not in and not
    /// dropped, in the request's order.
    pub fn next_load(&self) -> Option<usize> {
        self.targets
            .iter()
            .map(|&index| &self.panoramas[index])
            .find(|panorama| panorama.state == RowState::Absent && !panorama.dropped)
            .map(|panorama| panorama.record)
    }

    /// The read of `record` was asked for.
    pub fn requested(&mut self, record: usize) {
        if let Some(index) = self.index_of(record) {
            self.panoramas[index].state = RowState::Reading;
        }
    }

    /// The read of `record` failed: it is asked for again later.
    pub fn failed(&mut self, record: usize) {
        if let Some(index) = self.index_of(record) {
            self.panoramas[index].state = RowState::Absent;
        }
    }

    /// `record` is uploaded, taking `bytes`. Whether it is still a target:
    /// if not, the caller lets it go at once (`0x5DAB40` leaves a removed
    /// row's late read unprotected).
    pub fn arrived(&mut self, record: usize, bytes: usize) -> bool {
        let Some(index) = self.index_of(record) else {
            return false;
        };
        let wanted = self.targets.contains(&index) && !self.panoramas[index].dropped;
        let panorama = &mut self.panoramas[index];
        if wanted {
            panorama.state = RowState::Resident;
            panorama.bytes = bytes;
        } else {
            panorama.state = RowState::Absent;
            panorama.bytes = 0;
        }
        wanted
    }

    /// What the held panoramas take.
    pub fn resident_bytes(&self) -> usize {
        self.panoramas
            .iter()
            .filter(|panorama| panorama.state == RowState::Resident)
            .map(|panorama| panorama.bytes)
            .sum()
    }

    /// Under pressure: drops targets by `0x5D5EB0`'s choice until what is
    /// held fits in `budget`, the first not yet in before the first in.
    /// Every target is a panorama, ranked 1000 or 999, so the choice is the
    /// first of the higher rank. Returns what to let go.
    pub fn relieve(&mut self, offset: u16, budget: usize) -> Vec<Action> {
        let mut actions = Vec::new();
        while self.resident_bytes() > budget {
            let live = self
                .targets
                .iter()
                .copied()
                .filter(|&index| !self.panoramas[index].dropped)
                .collect::<Vec<_>>();
            let Some(choice) = pressure_choice(
                live.iter().map(|&index| {
                    let panorama = &self.panoramas[index];
                    (i32::from(panorama.section), panorama.state)
                }),
                offset,
                false,
            ) else {
                break;
            };
            let panorama = &mut self.panoramas[live[choice]];
            panorama.dropped = true;
            if panorama.state != RowState::Absent {
                actions.push(Action::Release(panorama.record));
            }
            panorama.state = RowState::Absent;
            panorama.bytes = 0;
        }
        actions
    }

    /// Drops every target, as the pressure of an allocation that failed
    /// asks of `0x5D5EB0` before anything the world stands on.
    pub fn relieve_all(&mut self, offset: u16) -> Vec<Action> {
        let mut actions = self.relieve(offset, 0);
        for &index in &self.targets {
            let panorama = &mut self.panoramas[index];
            if !panorama.dropped {
                panorama.dropped = true;
                if panorama.state != RowState::Absent {
                    actions.push(Action::Release(panorama.record));
                }
                panorama.state = RowState::Absent;
            }
        }
        actions
    }

    /// The scenes drawn from `camera_section` (`0x5E96B0`, `0x5E99C0`): its
    /// list in order, up to [`DRAW_CAPACITY`], each a held panorama's.
    pub fn drawn(&self, sections: &DrivableSections, camera_section: Option<u16>) -> Vec<u16> {
        let Some(list) = camera_section.and_then(|section| sections.visible_from(section)) else {
            return Vec::new();
        };
        list.iter()
            .take(DRAW_CAPACITY)
            .copied()
            .filter(|&scene| {
                self.panoramas.iter().any(|panorama| {
                    panorama.state == RowState::Resident && panorama.scenes.contains(&scene)
                })
            })
            .collect()
    }

    /// The held panoramas' names for the run log: `199+` held and drawn,
    /// `199` held, `199?` reading, `199-` dropped.
    pub fn summary(&self, drawn: &[u16]) -> String {
        self.targets
            .iter()
            .map(|&index| {
                let panorama = &self.panoramas[index];
                let mark = if panorama.dropped {
                    "-"
                } else {
                    match panorama.state {
                        RowState::Absent => "_",
                        RowState::Reading => "?",
                        RowState::Resident
                            if panorama.scenes.iter().any(|scene| drawn.contains(scene)) =>
                        {
                            "+"
                        }
                        RowState::Resident => "",
                    }
                };
                format!("{}{mark}", panorama.section)
            })
            .collect::<Vec<_>>()
            .join(" ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const L4RA: &str = "../nfsu2/TRACKS/L4RA.BUN";
    const L4RG: &str = "../nfsu2/TRACKS/L4RG.BUN";

    /// Bayview's six panoramas the v66 cook kept, by record and section
    /// (`n5_handover_spec.json`'s `panorama:*` families).
    const SIX: [(usize, u16); 6] = [
        (282, 199),
        (355, 595),
        (365, 799),
        (385, 1499),
        (387, 1599),
        (392, 1899),
    ];

    fn six() -> PanoramaHold {
        PanoramaHold::new(
            SIX.iter()
                .map(|&(record, section)| (record, section, vec![section])),
        )
    }

    /// `n5_handover_spec.json`, `panorama:199` to `panorama:1899`: each of
    /// the six ranks 1000 reserved and 999 cached or integrated.
    #[test]
    fn a_panorama_ranks_highest_under_pressure() {
        for (_, section) in SIX {
            let section = i32::from(section);
            assert_eq!(pressure_rank(section, RowState::Reading, 20, false), 1000);
            assert_eq!(pressure_rank(section, RowState::Resident, 20, false), 999);
        }
    }

    /// `n5_memory_spec.json`'s `record_A_*` and `allow_ordinary` families:
    /// the X and Y rows, the sky's Z, the collision rows and the metadata
    /// row, each absent and in.
    #[test]
    fn the_other_rows_rank_as_the_memory_packet_says() {
        let cases: [(i32, RowState, bool, u32); 14] = [
            (0, RowState::Absent, false, 0),
            (0, RowState::Resident, false, 0),
            (2400, RowState::Absent, false, 2),
            (2400, RowState::Resident, false, 1),
            (2500, RowState::Absent, false, 2),
            (2500, RowState::Resident, false, 1),
            (2401, RowState::Absent, false, 3),
            (2510, RowState::Resident, false, 2),
            (2600, RowState::Absent, false, 0),
            (121, RowState::Absent, false, 0),
            (1728, RowState::Resident, false, 0),
            (120, RowState::Absent, false, 0),
            (120, RowState::Absent, true, 11),
            (199, RowState::Absent, false, 1000),
        ];
        for (section, state, allow, rank) in cases {
            assert_eq!(
                pressure_rank(section, state, 20, allow),
                rank,
                "{section} {state:?} {allow}"
            );
        }
    }

    /// `n5_memory_spec.json`'s `pressure_fits_or_drops` at 128 bytes: of the
    /// targets 199, 120 and 2500, all reserved, the chooser takes 199 and
    /// then 2500, and never the collision row 120.
    #[test]
    fn pressure_drops_the_panorama_first_then_the_y_row() {
        let mut targets = vec![
            (199, RowState::Reading),
            (120, RowState::Reading),
            (2500, RowState::Reading),
        ];
        let first = pressure_choice(targets.iter().copied(), 20, false).expect("a choice");
        assert_eq!(targets.remove(first).0, 199);
        let second = pressure_choice(targets.iter().copied(), 20, false).expect("a choice");
        assert_eq!(targets.remove(second).0, 2500);
        assert_eq!(pressure_choice(targets.iter().copied(), 20, false), None);
        // Ties keep the first: two panoramas in, the earlier goes.
        assert_eq!(
            pressure_choice(
                [(799, RowState::Resident), (199, RowState::Resident)],
                20,
                false
            ),
            Some(0)
        );
        // One not yet in outranks one in, wherever it stands.
        assert_eq!(
            pressure_choice(
                [(799, RowState::Resident), (199, RowState::Reading)],
                20,
                false
            ),
            Some(1)
        );
    }

    /// The hold follows the car's section: a change lets go of what the new
    /// request does not name, a late read of a released panorama is let go
    /// on landing, and pressure drops the first one in until the rest fit.
    #[test]
    fn the_hold_follows_the_car_and_gives_way_under_pressure() {
        let Ok(bundle) = std::fs::read(L4RA) else {
            return;
        };
        let sections = DrivableSections::parse(&bundle).expect("visible sections");
        let mut hold = six();
        // Section 101, the far west, asks for A99 alone of the six.
        assert!(hold.observe(&sections, Some(101)).is_empty());
        assert_eq!(hold.next_load(), Some(282));
        hold.requested(282);
        assert_eq!(hold.next_load(), None);
        assert!(hold.arrived(282, 300_000));
        assert_eq!(hold.drawn(&sections, Some(101)), vec![199]);
        // A second observation of the same section changes nothing.
        assert!(hold.observe(&sections, Some(101)).is_empty());
        // Off every section: nothing is asked for, A99 goes.
        assert_eq!(hold.observe(&sections, None), vec![Action::Release(282)]);
        assert_eq!(hold.drawn(&sections, Some(101)), Vec::<u16>::new());
        // A section asking for several: each is read in turn.
        let busy = sections
            .visible
            .iter()
            .map(|(section, _)| *section)
            .max_by_key(|&section| hold.requested_by(&sections, section).len())
            .expect("a section");
        hold.observe(&sections, Some(busy));
        let wanted = hold.targets.len();
        assert!(wanted >= 3, "{busy} asks for {wanted}");
        while let Some(record) = hold.next_load() {
            hold.requested(record);
            assert!(hold.arrived(record, 100));
        }
        assert_eq!(hold.resident_bytes(), 100 * wanted);
        // Room for two: the first targets go, in order.
        let first = hold.panoramas[hold.targets[0]].record;
        let released = hold.relieve(sections.offset, 200);
        assert_eq!(released.len(), wanted - 2);
        assert_eq!(released[0], Action::Release(first));
        assert_eq!(hold.resident_bytes(), 200);
        // A dropped one is not asked for again until the section changes.
        assert_eq!(hold.next_load(), None);
        hold.observe(&sections, Some(101));
        hold.observe(&sections, Some(busy));
        assert!(hold.next_load().is_some());
        // A read in flight when its section is left is let go on landing.
        let record = hold.next_load().unwrap();
        hold.requested(record);
        hold.observe(&sections, None);
        assert!(!hold.arrived(record, 100));
    }

    /// `n5_selection_spec.json`'s `group:A:76024` at capacity 384: the
    /// request of a member of Bayview's first group (601 and 519) is the
    /// union of both lists, 67 sections, with `PAN_SkylineLandmarks` (799)
    /// among them.
    #[test]
    fn a_group_asks_for_its_members_lists() {
        let Ok(bundle) = std::fs::read(L4RA) else {
            return;
        };
        let sections = DrivableSections::parse(&bundle).expect("visible sections");
        let expected: [u16; 67] = [
            198, 377, 399, 502, 503, 504, 506, 507, 508, 509, 519, 522, 523, 524, 526, 527, 528,
            529, 539, 543, 550, 598, 599, 601, 602, 605, 606, 607, 608, 609, 610, 614, 616, 621,
            622, 625, 626, 627, 628, 629, 630, 634, 636, 799, 899, 1341, 1342, 2413, 2430, 2513,
            2530, 501, 505, 510, 511, 512, 513, 514, 515, 521, 525, 530, 531, 532, 533, 534, 535,
        ];
        assert_eq!(sections.requested(601), expected.to_vec());
        assert_eq!(sections.requested(519), expected.to_vec());
        assert_eq!(six().requested_by(&sections, 601), vec![2]);
    }

    /// `n5_selection_spec.json`'s `draw:A:33484`: a camera at
    /// (-2863.8, 2443.1) is in section 101, whose list draws 101 to 104,
    /// 121 to 124, `A99`, 2401 and 2501; with `A99` held it is drawn, and
    /// without it nothing stands in.
    #[test]
    fn the_camera_section_draws_its_list() {
        let Ok(bundle) = std::fs::read(L4RA) else {
            return;
        };
        let sections = DrivableSections::parse(&bundle).expect("visible sections");
        let camera = sections.at([-2863.825_2, 2443.082_3]);
        assert_eq!(camera, Some(101));
        assert_eq!(
            sections.visible_from(101).expect("101's list"),
            &[101, 102, 103, 104, 121, 122, 123, 124, 199, 2401, 2501]
        );
        let mut hold = six();
        assert_eq!(hold.drawn(&sections, camera), Vec::<u16>::new());
        hold.observe(&sections, camera);
        hold.requested(282);
        hold.arrived(282, 1);
        assert_eq!(hold.drawn(&sections, camera), vec![199]);
        // Off-grid (`off_grid_live_list`): no panorama.
        assert_eq!(hold.drawn(&sections, None), Vec::<u16>::new());
    }

    /// The six panoramas' listing sections, as the region bundle has them:
    /// how many drivable sections draw each, how many ask for each, and the
    /// first ones of each list.
    #[test]
    fn the_six_panoramas_are_listed_where_the_bundle_lists_them() {
        let Ok(bundle) = std::fs::read(L4RA) else {
            return;
        };
        let sections = DrivableSections::parse(&bundle).expect("visible sections");
        let hold = six();
        let expected: [(u16, usize, usize, &[u16]); 6] = [
            (199, 26, 26, &[101, 102, 103, 104]),
            (595, 103, 111, &[308, 309, 317, 318]),
            (799, 133, 147, &[303, 305, 306, 307]),
            (1499, 10, 11, &[905, 909, 1003, 1006]),
            (1599, 25, 30, &[607, 610, 614, 616]),
            (1899, 35, 39, &[402, 403, 404, 602]),
        ];
        for (index, (section, listing, asking, first)) in expected.into_iter().enumerate() {
            let listed = sections
                .visible
                .iter()
                .filter(|(_, seen)| seen.contains(&section))
                .map(|(drivable, _)| *drivable)
                .collect::<Vec<_>>();
            assert_eq!(listed.len(), listing, "{section} listed");
            assert_eq!(&listed[..4], first, "{section}");
            let asked = sections
                .visible
                .iter()
                .filter(|(drivable, _)| hold.requested_by(&sections, *drivable).contains(&index))
                .count();
            assert_eq!(asked, asking, "{section} asked for");
        }
    }

    /// Bayview's 21 panorama records the cook makes, by record and section
    /// (`cookall`'s panorama lines; `J99` is listed nowhere and left out).
    const BAYVIEW: [(usize, u16); 21] = [
        (281, 198),
        (282, 199),
        (342, 398),
        (343, 399),
        (354, 594),
        (355, 595),
        (356, 596),
        (357, 597),
        (358, 598),
        (359, 599),
        (360, 699),
        (363, 797),
        (364, 798),
        (365, 799),
        (366, 899),
        (369, 1098),
        (383, 1351),
        (385, 1499),
        (387, 1599),
        (388, 1699),
        (392, 1899),
    ];

    /// The PC screenshots beside the City Core car lot
    /// (`tools/research-panorama/pc-carlot-2026-10-09.webp`): the skyline
    /// one way, the cooling towers across the water the other. The car comes
    /// out of `CC_CAR_LOT_1` into section 515 (`E15`), whose request holds
    /// eight panoramas and whose list draws seven of them: the hills
    /// (`A98`, `E95`, `E98`), the shore (`C99`), the skyline's landmarks
    /// (`G99`), the industrial west across the water (`H99`) and the ocean
    /// (`E99`); `C98` is held for the group and drawn from elsewhere. Before
    /// cook schema 20 only `E95` and `G99` were panoramas here, carried by `D22`
    /// and `G29`, 2.0 km and 0.96 km off, past the cone's 700 m: none drew.
    #[test]
    fn the_city_core_car_lot_draws_its_skyline_and_the_far_shore() {
        let (Ok(bundle), Ok(globalb), Ok(paths), Ok(markers)) = (
            std::fs::read(L4RA),
            std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN"),
            std::fs::read("../nfsu2/TRACKS/ROUTESL4RA/PathsFreeRoam.bin"),
            std::fs::read("../nfsu2/TRACKS/ROUTESL4RA/TrackPosMarkersFreeRoam.bin"),
        ) else {
            return;
        };
        let sections = DrivableSections::parse(&bundle).expect("visible sections");
        let doors = crate::shops::entrances(
            &crate::shops::parse_shops(&globalb),
            &crate::shops::parse_zones(&paths),
            &crate::shops::parse_markers(&markers),
        );
        let lot = doors
            .iter()
            .find(|door| door.shop.name == "CC_CAR_LOT_1")
            .expect("the City Core car lot");
        let exit = lot.exit.expect("its exit");
        let car = sections.at([exit.position[0], exit.position[1]]);
        assert_eq!(car, Some(515));
        assert_eq!(sections.at(lot.zone.centre), Some(515));
        let mut hold = PanoramaHold::new(
            BAYVIEW
                .iter()
                .map(|&(record, section)| (record, section, vec![section])),
        );
        hold.observe(&sections, car);
        let held = hold
            .targets
            .iter()
            .map(|&index| hold.panoramas[index].section)
            .collect::<Vec<_>>();
        assert_eq!(held, vec![198, 399, 595, 598, 799, 899, 599, 398]);
        while let Some(record) = hold.next_load() {
            hold.requested(record);
            hold.arrived(record, 1);
        }
        assert_eq!(
            hold.drawn(&sections, car),
            vec![198, 399, 595, 598, 599, 799, 899]
        );
    }

    /// The City Core's towers behind the car lot (item 90, N5; the
    /// PC screenshot `pc-carlot-2026-10-09.webp`): section 515's
    /// request holds eleven far rows beside its eight panoramas, and its
    /// list draws eight of them, `M41` to `M47` but `M44`, `M50` and `E43`;
    /// `C77`, `D46` and `M48` are held for the group and drawn from
    /// elsewhere.
    #[test]
    fn the_car_lot_holds_and_draws_the_city_cores_towers() {
        const STREAM: &str = "../nfsu2/TRACKS/STREAML4RA.BUN";
        let Ok(bundle) = std::fs::read(L4RA) else {
            return;
        };
        let sections = DrivableSections::parse(&bundle).expect("visible sections");
        let directory = crate::track_streamer::parse_track_streamer(&bundle).expect("directory");
        let index =
            crate::vita_supplements::VitaSupplementIndex::build(&directory, STREAM).expect("index");
        let mut hold = PanoramaHold::new(
            index
                .held(Some(&sections))
                .into_iter()
                .map(|held| (held.record_index, held.section_number, held.scenes)),
        );
        hold.observe(&sections, Some(515));
        let far = |sections: &[u16]| {
            sections
                .iter()
                .copied()
                .filter(|&section| section % 100 < 94)
                .collect::<Vec<_>>()
        };
        let held = hold
            .targets
            .iter()
            .map(|&index| hold.panoramas[index].section)
            .collect::<Vec<_>>();
        assert_eq!(
            far(&held),
            vec![377, 1343, 1345, 543, 1341, 1342, 1346, 1347, 1350, 446, 1348]
        );
        while let Some(record) = hold.next_load() {
            hold.requested(record);
            hold.arrived(record, 1);
        }
        assert_eq!(
            far(&hold.drawn(&sections, Some(515))),
            vec![543, 1341, 1342, 1343, 1345, 1346, 1347, 1350]
        );
    }

    /// Region G (item 90, run 0123): from the test tracks' section 101 the
    /// original holds and draws `PAN_Skyline` (`A99`) alone, never
    /// `TRN_PANARAMAB_01` (241) nor the airport's ring (141), which only
    /// the other area's sections list.
    #[test]
    fn the_test_tracks_hold_their_skyline() {
        let Ok(bundle) = std::fs::read(L4RG) else {
            return;
        };
        let sections = DrivableSections::parse(&bundle).expect("visible sections");
        let directory =
            crate::track_streamer::parse_track_streamer(&bundle).expect("Region G's directory");
        let record_of = |name: &str| {
            directory
                .records
                .iter()
                .find(|record| record.name == name)
                .map(|record| record.index)
                .expect(name)
        };
        let mut hold = PanoramaHold::new([
            (record_of("A41"), 141, vec![141]),
            (record_of("A99"), 199, vec![199]),
            (record_of("B41"), 241, vec![241]),
        ]);
        hold.observe(&sections, Some(101));
        assert_eq!(hold.next_load(), Some(record_of("A99")));
        hold.requested(record_of("A99"));
        assert_eq!(hold.next_load(), None);
        hold.arrived(record_of("A99"), 1);
        assert_eq!(hold.drawn(&sections, Some(101)), vec![199]);
    }
}
