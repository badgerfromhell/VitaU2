//! The objective dialogues' bindings and input (item 70, research note N14 step 8,
//! `n14_dialogue_spec.json`; `0x4B5260`, `0x4991B0`, `0x499160`,
//! `0x498F00`, `0x495270`, `0x495290`, `0x4B5300`, `0x4998E0`, `0x499690`,
//! `0x512920`, `0x4FFEA0`).
//!
//! Two original packages carry them (`GLOBAL/InGameCommon.bun`):
//!
//! - **`UI_EngageEventDialog.fng`** (90 objects): the body `DE075B62`, the
//!   subject `2C167533`, the sender `FECED617`, the button rows `949F4947`,
//!   `949F4948` and `B1000CC8` and the buttons `Accept_Button` `D72F002A`,
//!   `Cancel_Button` `63857DE0` and `Button3` `B8A7C6CE`. A zone present
//!   with a resource shows only the third button (`DE02CF84`), with the
//!   resource's typed body and subject (`0x514860`, `0x514910`); with a
//!   generic row, the row's text (`0x515160`, `0x515250`). Both add the
//!   sender line.
//! - **`UI_EngageShopDialog.fng`** (72 objects): the body `04A04E7C`, the
//!   subject `02EDBDE5` and the accept button, which a failed task turns
//!   into its retry.
//!
//! The title is always written (`0x537950` of `0x50D2D0(83A9D8)`); a
//! missing zone writes nothing else. The functions give what is written and
//! the actions an event takes, not FEng's drawing, which is settled.

use crate::objective_task::{self as task, Progress, Retry, Task};
use crate::sms_data::{GenericRow, Resource};

pub const ACCEPT: u32 = 0xD72F_002A;
pub const CANCEL: u32 = 0x6385_7DE0;
pub const THIRD: u32 = 0xB8A7_C6CE;
pub const BODY: u32 = 0xDE07_5B62;
pub const SUBJECT: u32 = 0x2C16_7533;
pub const SENDER: u32 = 0xFECE_D617;
pub const THIRD_LABEL: u32 = 0xDE02_CF84;
pub const SENDER_LINE: u32 = 0x9F29_D70D;
pub const SHOP_BODY: u32 = 0x04A0_4E7C;
pub const SHOP_SUBJECT: u32 = 0x02ED_BDE5;

/// The event dialog's events (`0x498F00`).
pub mod event {
    pub const INITIAL: u32 = 0x35F8_620B;
    pub const SELECT: u32 = 0x0C40_7210;
    pub const BACK: u32 = 0x911A_B364;
    pub const LEFT: u32 = 0x9120_409E;
    pub const RIGHT: u32 = 0xB597_1BF1;
}

/// The resource types' body and subject keys (`0x5148F4`, `0x5149A4`).
fn resource_keys(kind: u8) -> (u32, u32) {
    crate::reward_choices::RESOURCE_KEYS
        .get(usize::from(kind).wrapping_sub(1))
        .copied()
        .unwrap_or((0, 0))
}

/// A text written to an object.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Write {
    pub object: u32,
    /// The language key, if the text is one.
    pub key: Option<u32>,
    /// The native formatter that builds it.
    pub formatter: Option<&'static str>,
    /// The generic row it formats (the row's index).
    pub row: Option<usize>,
    /// A literal (the empty subject of a failed task's shop).
    pub literal: Option<&'static str>,
}

impl Write {
    fn key(object: u32, key: u32) -> Self {
        Self {
            object,
            key: Some(key),
            formatter: None,
            row: None,
            literal: None,
        }
    }

    fn formatted(object: u32, key: Option<u32>, formatter: &'static str) -> Self {
        Self {
            key,
            formatter: Some(formatter),
            ..Self::key(object, 0)
        }
    }
}

/// An event dialog's display (`0x4991B0`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EventDisplay {
    pub writes: Vec<Write>,
    /// (object, visible).
    pub visibility: Vec<(u32, bool)>,
    /// (object, enabled).
    pub enabled: Vec<(u32, bool)>,
    /// The objects faded in (`FadeIn`, restarted).
    pub fades: Vec<u32>,
    /// `838578`: 1 a magazine scene, 2 a DVD one.
    pub scene_kind: Option<u32>,
}

/// `0x4991B0`: with no active zone only the title is written.
pub fn event_display(
    zone: bool,
    resource: Option<&Resource>,
    generic: Option<&GenericRow>,
) -> EventDisplay {
    let mut out = EventDisplay::default();
    if !zone {
        return out;
    }
    if let Some(r) = resource {
        out.scene_kind = match r.kind {
            1 | 3 => Some(1),
            2 | 4 => Some(2),
            _ => None,
        };
        out.visibility = vec![
            (0x949F_4947, false),
            (0x949F_4948, false),
            (ACCEPT, false),
            (CANCEL, false),
            (0xB100_0CC8, true),
            (THIRD, true),
        ];
        out.enabled = vec![(ACCEPT, false), (CANCEL, false), (THIRD, true)];
        out.fades = vec![0xB100_0CC8, THIRD];
        let (body, subject) = resource_keys(r.kind);
        out.writes.push(Write::key(THIRD, THIRD_LABEL));
        out.writes
            .push(Write::formatted(BODY, Some(body), "514860"));
        out.writes
            .push(Write::formatted(SUBJECT, Some(subject), "514910"));
    } else if let Some(row) = generic {
        out.writes.push(Write {
            row: Some(row.index),
            ..Write::formatted(BODY, None, "515160")
        });
        out.writes.push(Write {
            row: Some(row.index),
            ..Write::formatted(SUBJECT, None, "515250")
        });
    } else {
        return out;
    }
    out.writes.push(Write::formatted(
        SENDER,
        Some(SENDER_LINE),
        "4FFA50(128,key),537B80(format,arg40)",
    ));
    out
}

/// What an input does.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// Selects a button.
    Select(u32),
    Call(&'static str),
    /// A call on a row (`0x541120` starts the task, `0x4031C0` cancels a
    /// generic one), with the opaque id the career holds it by.
    CallRow(&'static str, Option<u32>),
    CallEvent(&'static str, u32),
    CallShop(&'static str, u32),
    FlowPop(u32),
    PackageEvent(u32),
    Retry(Retry),
    Cancel {
        found: bool,
    },
    /// The settled normal shop entry (`0x499640`).
    NormalShopEntry,
}

/// The event dialog's state at an input (`0x4B5300`, `0x498F00`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EventInput {
    pub zone: bool,
    pub resource: bool,
    pub generic: bool,
    /// `career + 8704`: the selected objective exists.
    pub career_8704: bool,
    /// `career + 8714`: its generic row.
    pub generic_8714: Option<u32>,
    /// `career + 8710`: its resource.
    pub resource_8710: Option<u32>,
    pub selected: u32,
}

/// `0x498F00`. `button` is the control the event came from.
pub fn event_input(code: u32, button: u32, a: &EventInput) -> Vec<Action> {
    let resource = a.zone && a.resource;
    let mut actions = Vec::new();
    match code {
        event::INITIAL => {
            actions.push(Action::Select(if resource { THIRD } else { CANCEL }));
            actions.push(Action::Call("5251A0"));
        }
        event::SELECT => {
            if button == ACCEPT {
                if a.career_8704 && a.generic_8714.is_some() {
                    actions.push(Action::CallRow("541120", a.generic_8714));
                    actions.push(Action::FlowPop(1));
                }
                actions.push(Action::PackageEvent(8));
            } else if button == THIRD && a.career_8704 && a.resource_8710.is_some() {
                actions = vec![
                    Action::PackageEvent(8),
                    Action::Call("5010E0"),
                    Action::Call("498E70"),
                ];
            } else if button == CANCEL {
                if a.zone && a.generic {
                    actions.push(Action::CallRow(
                        "4031C0",
                        if a.career_8704 { a.generic_8714 } else { None },
                    ));
                }
                actions.push(Action::Call("511280"));
                actions.push(Action::FlowPop(1));
                actions.push(Action::PackageEvent(10));
            }
        }
        event::BACK => {
            if !resource {
                actions.push(Action::FlowPop(1));
            }
        }
        event::LEFT | event::RIGHT => {
            let target = if code == event::LEFT { ACCEPT } else { CANCEL };
            if !resource && a.selected != target {
                actions.push(Action::Select(target));
                actions.push(Action::PackageEvent(if target == ACCEPT { 4 } else { 5 }));
            }
        }
        _ => {}
    }
    actions
}

/// The shop's subject keys by its kind (`0x4FFEE8`); a kind past 5 has none.
pub const SHOP_SUBJECTS: [u32; 6] = [
    0x7CE2_1662,
    0xA5F0_4BD7,
    0x0B92_53E9,
    0xAF25_8EE8,
    0x4DC0_A646,
    0xA4E5_EE6C,
];
/// The special shop (`0x4FFEA0`) and its subject.
pub const SPECIAL_SHOP: u32 = 0x7FC8_D0D0;
pub const SPECIAL_SHOP_SUBJECT: u32 = 0x6AA6_54C5;

/// `0x4FFEA0`.
pub fn shop_subject(shop_hash: u32, kind: u8) -> u32 {
    if shop_hash == SPECIAL_SHOP {
        return SPECIAL_SHOP_SUBJECT;
    }
    SHOP_SUBJECTS.get(usize::from(kind)).copied().unwrap_or(0)
}

/// `0x512920`: kind 0 says the same thing; otherwise the shop's own
/// `<name>_BODY` unless its first progress row's complete byte is 5 or the
/// language has none, then the generic one.
pub fn shop_body(
    name: &str,
    kind: u8,
    progress: &[Progress],
    shop_hash: u32,
    has_translation: &dyn Fn(u32) -> bool,
) -> u32 {
    if kind == 0 {
        return 0x987E_ECDA;
    }
    let complete = progress
        .iter()
        .find(|p| p.hash == shop_hash)
        .is_some_and(|p| p.complete6 == 5);
    let key = crate::career::bstring_hash(&format!("{name}_BODY"));
    if complete || !has_translation(key) {
        0x15D6_B438
    } else {
        key
    }
}

/// A shop dialog's display (`0x4998E0`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShopDisplay {
    pub writes: Vec<Write>,
}

/// What the shop dialog is for.
pub struct ShopView<'a> {
    pub name: &'a str,
    pub hash: u32,
    pub kind: u8,
}

/// `0x4998E0`: a failed task writes its failure and the retry; a running
/// one the task's text; without a task, the shop's.
pub fn shop_display(
    task: &Task,
    shop: Option<&ShopView>,
    progress: &[Progress],
    has_translation: &dyn Fn(u32) -> bool,
) -> ShopDisplay {
    let mut writes = Vec::new();
    if task.row.is_some() {
        if task.failed != 0 {
            writes.push(Write::key(SHOP_BODY, 0xC4DF_3B44));
            writes.push(Write::key(ACCEPT, 0x039D_F715));
            writes.push(Write {
                literal: Some(""),
                key: None,
                ..Write::key(SHOP_SUBJECT, 0)
            });
        } else if let Some(shop) = shop {
            writes.push(Write::key(SHOP_SUBJECT, shop_subject(shop.hash, shop.kind)));
            writes.push(Write::formatted(
                SHOP_BODY,
                Some(0xE514_579D),
                "515330 fallbackC01A6F63",
            ));
        }
    } else if let Some(shop) = shop {
        writes.push(Write::key(
            SHOP_BODY,
            shop_body(shop.name, shop.kind, progress, shop.hash, has_translation),
        ));
        writes.push(Write::key(SHOP_SUBJECT, shop_subject(shop.hash, shop.kind)));
        writes.push(Write::key(
            ACCEPT,
            if shop.kind == 0 {
                0x67F5_5A89
            } else {
                0x054B_17DC
            },
        ));
    }
    ShopDisplay { writes }
}

/// The shop dialog's input result.
#[derive(Clone, Debug, PartialEq)]
pub struct ShopInput {
    pub actions: Vec<Action>,
    /// `cleanup54`: set by a normal cancel or back, read by the destructor
    /// (`0x500B40`).
    pub cleanup54: bool,
}

/// `0x499690`. A task that failed turns accept into a retry and cancel and
/// back into its cancellation; `zone` is the retry's destination, `active`
/// the shop the dialog was opened for, `selected` the current button.
#[allow(clippy::too_many_arguments)]
pub fn shop_input(
    code: u32,
    button: u32,
    task: &mut Task,
    row: &GenericRow,
    progress: &mut [Progress],
    zone: Option<[f32; 3]>,
    active_shop: u32,
    selected: u32,
) -> ShopInput {
    let failed = task.row.is_some() && task.failed != 0;
    let mut out = ShopInput {
        actions: Vec::new(),
        cleanup54: false,
    };
    match code {
        event::INITIAL => {
            out.actions = vec![Action::CallEvent("51DE60", 10), Action::Select(CANCEL)];
        }
        event::SELECT if button == ACCEPT => {
            if failed {
                out.actions = vec![
                    Action::Retry(task::retry(task, zone)),
                    Action::PackageEvent(10),
                ];
            } else {
                out.actions = vec![Action::NormalShopEntry];
            }
        }
        event::SELECT if button == CANCEL => {
            if failed {
                let found = task::cancel(task, row, progress);
                out.actions = vec![
                    Action::Cancel { found },
                    Action::FlowPop(1),
                    Action::PackageEvent(10),
                ];
            } else {
                out.cleanup54 = true;
                out.actions = vec![
                    Action::CallShop("4031C0", active_shop),
                    Action::FlowPop(1),
                    Action::PackageEvent(10),
                ];
            }
        }
        event::BACK => {
            if failed {
                let found = task::cancel(task, row, progress);
                out.actions = vec![
                    Action::Cancel { found },
                    Action::FlowPop(1),
                    Action::PackageEvent(10),
                ];
            } else {
                out.cleanup54 = true;
                out.actions = vec![Action::FlowPop(1)];
            }
        }
        event::LEFT | event::RIGHT => {
            let target = if code == event::LEFT { ACCEPT } else { CANCEL };
            if selected != target {
                out.actions.push(Action::Select(target));
            }
            out.actions
                .push(Action::PackageEvent(if target == ACCEPT { 4 } else { 5 }));
        }
        _ => {}
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shop_subject_table_follows_the_kind() {
        assert_eq!(shop_subject(1, 3), 0xAF25_8EE8);
        assert_eq!(shop_subject(SPECIAL_SHOP, 3), SPECIAL_SHOP_SUBJECT);
        assert_eq!(shop_subject(1, 6), 0);
        assert_eq!(shop_subject(1, 255), 0);
    }
}
