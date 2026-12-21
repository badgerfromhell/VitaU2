//! External controllers (ours; the original's PC build reads DirectInput's
//! devices, the port only the handheld's own buttons until now): which
//! controller is connected, where its buttons are read, and their bits in
//! the port's layout (`pad_bindings`). `main.rs` makes the calls; this
//! module decides.
//!
//! **Where a controller shows.** `sceCtrlGetControllerPortInfo` gives a
//! type for ports 0 to 4: port 0 the handheld's own (1, or 2 on a PS TV,
//! its virtual pad), ports 1 to 4 the paired controllers, 4 a DualShock 3
//! and 8 a DualShock 4 (`psp2common/ctrl.h`). A PS TV, and a handheld made
//! one by a plugin such as MiniVitaTV (`sceCtrlIsMultiControllerSupported`
//! 1), reads each controller at its own port. On a plain handheld a
//! DualShock plugin (ds4vita, ds34vita, VitaControl) marks port 1 in the
//! port info and puts the controller's buttons into port 0, which is where
//! they are read there ([`source`]); RetroArch's and SDL's Vita drivers read
//! them the same two ways.
//!
//! **Its buttons.** `sceCtrlPeekBufferPositive2`, the wireless read, keeps
//! L1, R1, L2, R2, L3 and R3 apart: there the handheld's L and R come back
//! as L1 and R1 (`0x400`, `0x800`) and `0x100`, `0x200` are L2 and R2,
//! whereas the plain read the handheld path keeps folds a pad's L1 and R1
//! into L and R and drops the rest. [`from_paired`] turns it into the
//! port's layout: L1 and R1 where the handheld's L and R are, so every
//! binding and every menu that tests them keeps working, and L2, R2, L3, R3
//! on the port's own bits. `sceCtrlPeekBufferPositiveExt2`, RetroArch's and
//! SDL's read, has the same layout but also returns the presses a system
//! dialog takes, the profile name's and the mark's keyboards (`main.rs`'s
//! IME) among them; the plain read the handheld keeps honours those, so the
//! wireless read is the one that matches it.
//!
//! With nothing connected the handheld is read exactly as before: the plain
//! read of port 0, its bits as they come ([`Source::Handheld`]).

use crate::pad_bindings::{
    Controller, CTRL_L2, CTRL_L3, CTRL_LTRIGGER, CTRL_R2, CTRL_R3, CTRL_RTRIGGER,
};

/// `SceCtrlExternalInputMode`: no controller on the port.
pub const TYPE_UNPAIRED: u8 = 0;
/// The handheld's own pad, port 0 of a Vita.
pub const TYPE_PHY: u8 = 1;
/// A PS TV's virtual pad, its port 0.
pub const TYPE_VIRT: u8 = 2;
pub const TYPE_DS3: u8 = 4;
pub const TYPE_DS4: u8 = 8;

/// `SceCtrlPortInfo`'s size, its first five bytes the ports' types.
pub const PORT_INFO_BYTES: usize = 16;

/// How many pad reads between two asks of the ports: about half a second
/// at the frame rates the port runs, so a controller is picked up or let
/// go within that, and the call stays off most frames.
pub const POLL_EVERY: u32 = 30;

/// The wireless read's bits (`psp2common/ctrl.h`), where they differ from
/// the plain read's.
pub const PAIRED_L3: u32 = 0x0000_0002;
pub const PAIRED_R3: u32 = 0x0000_0004;
pub const PAIRED_L2: u32 = 0x0000_0100;
pub const PAIRED_R2: u32 = 0x0000_0200;
pub const PAIRED_L1: u32 = 0x0000_0400;
pub const PAIRED_R1: u32 = 0x0000_0800;
/// SELECT, START, the D-pad and the four face buttons: the same bits in
/// both reads.
const SHARED: u32 = 0x0000_F0F9;

/// A controller on a port.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Connected {
    /// 1 to 4, `sceCtrlSetActuator`'s port too.
    pub port: i32,
    pub controller: Controller,
}

/// A port's type as a controller kind: none for an empty port and for the
/// handheld's or a PS TV's own pad. The types are flags in a byte; a
/// DualShock 4's bit wins over a DualShock 3's.
pub fn controller_of(kind: u8) -> Option<Controller> {
    match kind {
        TYPE_UNPAIRED | TYPE_PHY | TYPE_VIRT => None,
        kind if kind & TYPE_DS4 != 0 => Some(Controller::Ds4),
        kind if kind & TYPE_DS3 != 0 => Some(Controller::Ds3),
        _ => Some(Controller::Other),
    }
}

/// The first of ports 1 to 4 with a controller on it, from
/// `sceCtrlGetControllerPortInfo`'s bytes.
pub fn connected(info: &[u8; PORT_INFO_BYTES]) -> Option<Connected> {
    (1..5).find_map(|port| {
        controller_of(info[port]).map(|controller| Connected {
            port: port as i32,
            controller,
        })
    })
}

/// Where a frame's pad is read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// `sceCtrlPeekBufferPositive(0)`, its bits as they come: no
    /// controller, the handheld as it always was.
    Handheld,
    /// `sceCtrlPeekBufferPositive2(port)`, through [`from_paired`].
    Paired(i32),
}

/// `multi`, `sceCtrlIsMultiControllerSupported`: a PS TV, or a handheld a
/// plugin made one, reads the controller at its own port; a plain handheld
/// at port 0, where a DualShock plugin puts it.
pub fn source(connected: Option<Connected>, multi: bool) -> Source {
    match connected {
        None => Source::Handheld,
        Some(connected) if multi => Source::Paired(connected.port),
        Some(_) => Source::Paired(0),
    }
}

/// The wireless read's buttons in the port's layout (`pad_bindings`): L1 and
/// R1 as the handheld's L and R, L2, R2, L3, R3 on the port's own bits;
/// the PS button and the system's bits left out.
pub fn from_paired(buttons: u32) -> u32 {
    let mut out = buttons & SHARED;
    for (from, to) in [
        (PAIRED_L1, CTRL_LTRIGGER),
        (PAIRED_R1, CTRL_RTRIGGER),
        (PAIRED_L2, CTRL_L2),
        (PAIRED_R2, CTRL_R2),
        (PAIRED_L3, CTRL_L3),
        (PAIRED_R3, CTRL_R3),
    ] {
        if buttons & from != 0 {
            out |= to;
        }
    }
    out
}

/// The ports asked every [`POLL_EVERY`] reads, and what they last said.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Watch {
    reads: u32,
    asked: bool,
    connected: Option<Connected>,
}

impl Watch {
    /// One read: whether the ports are to be asked before it (the first
    /// read always).
    pub fn due(&mut self) -> bool {
        let due = !self.asked || self.reads >= POLL_EVERY;
        self.reads = if due { 0 } else { self.reads + 1 };
        due
    }

    /// The ports' answer (`None` when the call failed: nothing taken as
    /// connected); the controller it connected or let go, when it changed.
    pub fn answer(&mut self, info: Option<&[u8; PORT_INFO_BYTES]>) -> Option<Option<Connected>> {
        self.asked = true;
        let now = info.and_then(connected);
        (now != self.connected).then(|| {
            self.connected = now;
            now
        })
    }

    pub fn connected(&self) -> Option<Connected> {
        self.connected
    }
}

/// Whether a controller can vibrate: Player > Feedback is greyed without
/// one, as the original greys it without a force-feedback device
/// (`0x5B8240` reads `0x87078C` into the row's enabled byte, `0x4B7CD0`,
/// `0x4C4740`). sceCtrl tells a port's type, not its motors, so the port
/// takes a controller on ports 1 to 4 (a DualShock 3 or 4, each with two
/// motors) whose `sceCtrlSetActuator` took the motors' stop when it
/// connected (`answer`, the call's return, 0 or more). The handheld's own
/// pad and a PS TV's virtual pad have no motor and are no controller here.
pub fn vibrates(connected: Option<Connected>, answer: Option<i32>) -> bool {
    connected.is_some() && answer.is_some_and(|code| code >= 0)
}

/// The run log's line for a change.
pub fn change_line(now: Option<Connected>, multi: bool) -> String {
    match now {
        Some(connected) => format!(
            "{} on port {}, read at port {}",
            connected.controller.log(),
            connected.port,
            match source(now, multi) {
                Source::Paired(port) => port,
                Source::Handheld => 0,
            }
        ),
        None => "none: the handheld's buttons and the standard bindings".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pad_bindings::{
        CTRL_CIRCLE, CTRL_CROSS, CTRL_DOWN, CTRL_LEFT, CTRL_RIGHT, CTRL_SELECT, CTRL_SQUARE,
        CTRL_START, CTRL_TRIANGLE, CTRL_UP,
    };

    /// A controller that took the motors' stop vibrates; the handheld
    /// alone, or a controller whose call failed, does not.
    #[test]
    fn a_controller_that_takes_the_motors_vibrates() {
        let ds4 = connected(&info([TYPE_PHY, TYPE_DS4, 0, 0, 0]));
        assert!(vibrates(ds4, Some(0)));
        assert!(!vibrates(ds4, Some(-0x7FFF_FFFF)));
        assert!(!vibrates(ds4, None));
        let handheld = connected(&info([TYPE_PHY, 0, 0, 0, 0]));
        assert_eq!(handheld, None);
        assert!(!vibrates(handheld, Some(0)));
    }

    fn info(ports: [u8; 5]) -> [u8; PORT_INFO_BYTES] {
        let mut bytes = [0u8; PORT_INFO_BYTES];
        bytes[..5].copy_from_slice(&ports);
        bytes
    }

    /// A handheld alone, a PS TV with a DualShock 3 on port 1, a
    /// DualShock 4 on port 2, a plugin's mark on port 1 of a handheld.
    #[test]
    fn the_first_paired_port_is_the_controller() {
        assert_eq!(connected(&info([TYPE_PHY, 0, 0, 0, 0])), None);
        assert_eq!(connected(&info([TYPE_VIRT, 0, 0, 0, 0])), None);
        assert_eq!(
            connected(&info([TYPE_VIRT, TYPE_DS3, 0, 0, 0])),
            Some(Connected {
                port: 1,
                controller: Controller::Ds3
            })
        );
        assert_eq!(
            connected(&info([TYPE_VIRT, 0, TYPE_DS4, TYPE_DS3, 0])),
            Some(Connected {
                port: 2,
                controller: Controller::Ds4
            })
        );
        assert_eq!(controller_of(0x10), Some(Controller::Other));
        assert_eq!(controller_of(TYPE_DS4 | TYPE_DS3), Some(Controller::Ds4));
        // Port 0's own type never counts as a controller.
        assert_eq!(connected(&info([TYPE_DS4, 0, 0, 0, 0])), None);
    }

    /// Nothing connected reads the handheld as before; a PS TV the
    /// controller's port; a plain handheld with a plugin port 0.
    #[test]
    fn where_the_buttons_are_read() {
        let ds4 = Connected {
            port: 2,
            controller: Controller::Ds4,
        };
        assert_eq!(source(None, true), Source::Handheld);
        assert_eq!(source(None, false), Source::Handheld);
        assert_eq!(source(Some(ds4), true), Source::Paired(2));
        assert_eq!(source(Some(ds4), false), Source::Paired(0));
    }

    /// The wireless layout to the port's: the shared bits through, L1 and R1
    /// onto L and R, the other four onto the port's own, the PS button and
    /// the system's bits dropped.
    #[test]
    fn the_wireless_bits_in_the_ports_layout() {
        let shared = CTRL_SELECT
            | CTRL_START
            | CTRL_UP
            | CTRL_RIGHT
            | CTRL_DOWN
            | CTRL_LEFT
            | CTRL_TRIANGLE
            | CTRL_CIRCLE
            | CTRL_CROSS
            | CTRL_SQUARE;
        assert_eq!(shared, SHARED);
        assert_eq!(from_paired(shared), shared);
        assert_eq!(from_paired(PAIRED_L1), CTRL_LTRIGGER);
        assert_eq!(from_paired(PAIRED_R1), CTRL_RTRIGGER);
        assert_eq!(from_paired(PAIRED_L2), CTRL_L2);
        assert_eq!(from_paired(PAIRED_R2), CTRL_R2);
        assert_eq!(from_paired(PAIRED_L3 | PAIRED_R3), CTRL_L3 | CTRL_R3);
        // PS, headphones, volume and power.
        assert_eq!(
            from_paired(0x0001_0000 | 0x0008_0000 | 0x0030_0000 | 0x4000_0000),
            0
        );
        assert_eq!(
            from_paired(PAIRED_L1 | PAIRED_L2 | CTRL_CROSS),
            CTRL_LTRIGGER | CTRL_L2 | CTRL_CROSS
        );
    }

    /// Asked at the first read and every thirty-first after; a change
    /// reported once, a failed call read as nothing connected.
    #[test]
    fn the_ports_are_asked_now_and_then_and_changes_reported_once() {
        let mut watch = Watch::default();
        assert!(watch.due());
        let ds3 = info([TYPE_VIRT, TYPE_DS3, 0, 0, 0]);
        let none = info([TYPE_VIRT, 0, 0, 0, 0]);
        assert_eq!(watch.answer(Some(&none)), None);
        for _ in 0..POLL_EVERY {
            assert!(!watch.due());
        }
        assert!(watch.due());
        let change = watch.answer(Some(&ds3));
        assert_eq!(
            change.map(|now| now.map(|c| c.controller)),
            Some(Some(Controller::Ds3))
        );
        assert_eq!(watch.answer(Some(&ds3)), None);
        assert_eq!(watch.connected().map(|c| c.port), Some(1));
        assert_eq!(watch.answer(None), Some(None));
        assert_eq!(watch.connected(), None);
        assert!(change_line(watch.connected(), true).starts_with("none"));
        let line = change_line(
            Some(Connected {
                port: 1,
                controller: Controller::Ds4,
            }),
            false,
        );
        assert_eq!(line, "ds4 on port 1, read at port 0");
    }
}
