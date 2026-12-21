//! The retained message manager (item 70, research note N14 step 2,
//! `n14_sms_spec.json`; `0x529670`, `0x5295F0`, `0x514CB0`, `0x514DC0`,
//! `0x5014C0`, `0x514D80`, `0x5014F0`, `0x514E80`).
//!
//! The manager lives in the career at `+0x5D20`: 256 entries of 20 bytes
//! and a header at `+0x1400` (the retained count), `+0x1404` (the pending
//! count, cached), `+0x140C` (the notification: the envelope flashes) and
//! `+0x1410` (the last zone a message came from). An entry points at its
//! definition (`sms_data::MessageDef`, here an index: the pointer's
//! identity), then four flag bytes (`+4` read, `+5` the automatic popup
//! shown, `+6` deleted, `+7` filed) and three overrides (`+8` the body's
//! key, `+C` the argument, `+10` the subject's key); the overrides are zero
//! unless the generic factory made the message.
//!
//! The save keeps all 256 rows by the definition's name hash and the three
//! header words (`0x1409` bytes at the career's wire `1538`); a restore
//! finds each row's definition by hash (the first), drops the rows whose
//! definition is gone, and recounts the pending ones.

use crate::language::Strings;
use crate::sms_data::{message_keys, message_text, Made, MessageData};

/// The buffer's room (`0x100` entries).
pub const CAPACITY: usize = 256;
/// A row of the save.
pub const ROW_BYTES: usize = 20;
/// All rows and the header: `0x1409`.
pub const WIRE_BYTES: usize = CAPACITY * ROW_BYTES + 9;

/// An entry's four flag bytes (`+4..+7`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Flags {
    pub read: u8,
    pub popup_shown: u8,
    pub deleted: u8,
    pub filed: u8,
}

impl Flags {
    pub fn to_bytes(self) -> [u8; 4] {
        [self.read, self.popup_shown, self.deleted, self.filed]
    }

    pub fn from_bytes(bytes: [u8; 4]) -> Self {
        Self {
            read: bytes[0],
            popup_shown: bytes[1],
            deleted: bytes[2],
            filed: bytes[3],
        }
    }
}

/// One retained message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The definition, an index into `MessageData::messages`.
    pub definition: usize,
    pub flags: Flags,
    /// `+8`: the body's key override.
    pub body: u32,
    /// `+C`: the argument's key.
    pub argument: u32,
    /// `+10`: the subject's key override.
    pub subject: u32,
}

impl Entry {
    /// `0x514CF0`'s test: not read and not deleted.
    pub fn is_pending(&self) -> bool {
        self.flags.read == 0 && self.flags.deleted != 1
    }
}

/// The manager.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Manager {
    /// The retained messages in the order they arrived; the count is the
    /// length (`+0x1400`).
    pub entries: Vec<Entry>,
    /// `+0x1404`: the pending count as the natives keep it. It moves with
    /// every mutation and is recounted by a restore; a read or a delete the
    /// natives did not account for would leave it apart from
    /// [`Manager::pending_count`].
    pub pending: u32,
    /// `+0x140C`: set by an arrival, cleared when the popup shows.
    pub notification: u8,
    /// `+0x1410`: the last zone an arrival came from.
    pub last_zone: u32,
}

impl Manager {
    /// `0x514CB0`: the definition is already retained (the pointer's
    /// identity), deleted or not.
    pub fn retained(&self, definition: usize) -> bool {
        self.entries.iter().any(|e| e.definition == definition)
    }

    /// `0x529670`: a new entry, or `None` when the definition is retained
    /// or the buffer full. The pending count moves on and the notification
    /// is set.
    pub fn append(
        &mut self,
        definition: usize,
        body: u32,
        subject: u32,
        argument: u32,
    ) -> Option<usize> {
        if self.retained(definition) || self.entries.len() >= CAPACITY {
            return None;
        }
        self.entries.push(Entry {
            definition,
            flags: Flags::default(),
            body,
            argument,
            subject,
        });
        self.pending = self.pending.wrapping_add(1);
        self.notification = 1;
        Some(self.entries.len() - 1)
    }

    /// `0x5295F0`: an entry with no overrides.
    pub fn append_plain(&mut self, definition: usize) -> Option<usize> {
        self.append(definition, 0, 0, 0)
    }

    /// The generic factory's message (`0x5338C0` ends in `0x529670`).
    pub fn append_made(&mut self, made: &Made) -> Option<usize> {
        self.append(made.message, made.body, made.subject, made.argument)
    }

    /// `0x514CF0`, `0x514D30`: the entries not read and not deleted.
    pub fn pending_count(&self) -> u32 {
        self.entries.iter().filter(|e| e.is_pending()).count() as u32
    }

    /// `0x514DC0`: marks an entry read. The pending count falls once, and
    /// only if the entry was not read already. Returns whether `861E84` is
    /// set: the career's state is neither 0 nor 9 and the entry changed.
    pub fn read(&mut self, index: usize, career_state: u32) -> bool {
        let Some(entry) = self.entries.get_mut(index) else {
            return false;
        };
        if entry.flags.read == 1 {
            return false;
        }
        entry.flags.read = 1;
        self.pending = self.pending.wrapping_sub(1);
        career_state != 0 && career_state != 9
    }

    /// `0x5014C0`: deleted and read. The pending count falls only if the
    /// entry was neither (both old bytes differing from 1). The slot stays,
    /// with its identity, so the message cannot arrive again.
    pub fn delete(&mut self, index: usize) {
        let Some(entry) = self.entries.get_mut(index) else {
            return;
        };
        let decrement = entry.flags.deleted != 1 && entry.flags.read != 1;
        entry.flags.deleted = 1;
        entry.flags.read = 1;
        if decrement {
            self.pending = self.pending.wrapping_sub(1);
        }
    }

    /// `0x514D80`: every read entry is filed, a deleted one too. An unread
    /// one never moves.
    pub fn file_read(&mut self) {
        for entry in &mut self.entries {
            if entry.flags.read == 1 {
                entry.flags.filed = 1;
            }
        }
    }

    /// `0x514C70`: the automatic popups shown, every retained entry whose
    /// definition pops up by itself.
    pub fn mark_popups_shown(&mut self, data: &MessageData) {
        for entry in &mut self.entries {
            if data
                .messages
                .get(entry.definition)
                .is_some_and(|d| d.automatic_popup == 1)
            {
                entry.flags.popup_shown = 1;
            }
        }
    }

    /// An entry's subject (`0x5149C0`): the override's text formatted with
    /// the argument, or the definition's `_SUBJECT`.
    pub fn subject_text(&self, index: usize, data: &MessageData, strings: &Strings) -> String {
        let Some((entry, definition)) = self.entry_and_definition(index, data) else {
            return String::new();
        };
        let keys = message_keys(&definition.name, entry.body, entry.subject, entry.argument);
        message_text(strings, keys.subject, keys.subject_format, keys.argument)
    }

    /// An entry's body (`0x514B00`).
    pub fn body_text(&self, index: usize, data: &MessageData, strings: &Strings) -> String {
        let Some((entry, definition)) = self.entry_and_definition(index, data) else {
            return String::new();
        };
        let keys = message_keys(&definition.name, entry.body, entry.subject, entry.argument);
        message_text(strings, keys.body, keys.body_format, keys.argument)
    }

    fn entry_and_definition<'a>(
        &self,
        index: usize,
        data: &'a MessageData,
    ) -> Option<(&Entry, &'a crate::sms_data::MessageDef)> {
        let entry = self.entries.get(index)?;
        Some((entry, data.messages.get(entry.definition)?))
    }

    /// `0x5014F0`: the save. All 256 rows (an empty one is zero), each by
    /// the definition's name hash, then the retained count, the cached
    /// pending count and the notification byte.
    pub fn to_wire(&self, data: &MessageData) -> Vec<u8> {
        let mut out = Vec::with_capacity(WIRE_BYTES);
        for i in 0..CAPACITY {
            match self.entries.get(i) {
                Some(entry) => {
                    let hash = data.messages.get(entry.definition).map_or(0, |d| d.hash);
                    out.extend_from_slice(&hash.to_le_bytes());
                    out.extend_from_slice(&entry.flags.to_bytes());
                    out.extend_from_slice(&entry.body.to_le_bytes());
                    out.extend_from_slice(&entry.argument.to_le_bytes());
                    out.extend_from_slice(&entry.subject.to_le_bytes());
                }
                None => out.extend_from_slice(&[0; ROW_BYTES]),
            }
        }
        out.extend_from_slice(&(self.entries.len() as u32).to_le_bytes());
        out.extend_from_slice(&self.pending.to_le_bytes());
        out.push(self.notification);
        out
    }

    /// `0x514E80`: a restore. The notification byte is the save's; each of
    /// the 256 rows is joined to its definition by hash (the first, a zero
    /// hash none) and a row with none is dropped; the count is what is
    /// kept and the pending count is recounted from the flags. The last
    /// zone is not saved and is left as it was.
    pub fn from_wire(&mut self, bytes: &[u8], data: &MessageData) -> bool {
        if bytes.len() < WIRE_BYTES {
            return false;
        }
        let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        let mut entries = Vec::new();
        for i in 0..CAPACITY {
            let at = i * ROW_BYTES;
            let Some(definition) = data.message_by_hash(word(at)) else {
                continue;
            };
            entries.push(Entry {
                definition,
                flags: Flags::from_bytes(bytes[at + 4..at + 8].try_into().unwrap()),
                body: word(at + 8),
                argument: word(at + 12),
                subject: word(at + 16),
            });
        }
        self.notification = bytes[CAPACITY * ROW_BYTES + 8];
        self.entries = entries;
        self.pending = self.pending_count();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GLOBALB: &str = "../nfsu2/GLOBAL/GLOBALB.BUN";

    fn data() -> Option<MessageData> {
        MessageData::parse(&std::fs::read(GLOBALB).ok()?)
    }

    /// `514E80`'s compaction: a row whose hash matches nothing (or is 0)
    /// is dropped, the rest kept in order with their flags and overrides.
    #[test]
    fn a_restore_drops_rows_whose_definition_is_gone() {
        let Some(data) = data() else {
            return;
        };
        let last = data.messages.len() - 1;
        let mut manager = Manager::default();
        manager.append(0, 1, 2, 3);
        manager.append_plain(last);
        manager.entries[1].flags = Flags {
            read: 1,
            popup_shown: 0,
            deleted: 0,
            filed: 1,
        };
        let mut wire = manager.to_wire(&data);
        // A row between them whose hash names nothing, and one of zero.
        wire.copy_within(20..40, 60);
        wire[20..24].copy_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
        wire[40..60].fill(0);
        let mut restored = Manager::default();
        restored.last_zone = 77;
        assert!(restored.from_wire(&wire, &data));
        assert_eq!(restored.entries.len(), 2);
        assert_eq!(restored.entries[0].definition, 0);
        assert_eq!(
            (restored.entries[0].body, restored.entries[0].subject),
            (1, 2)
        );
        assert_eq!(restored.entries[1].definition, last);
        assert_eq!(restored.entries[1].flags.filed, 1);
        assert_eq!(restored.pending, 1);
        assert_eq!(restored.last_zone, 77);
        // A short stream restores nothing.
        assert!(!restored.from_wire(&wire[..WIRE_BYTES - 1], &data));
    }

    #[test]
    fn delete_read_and_file_move_the_count_as_the_natives_do() {
        let mut m = Manager::default();
        for i in 0..3 {
            m.append_plain(i);
        }
        assert_eq!((m.pending, m.pending_count()), (3, 3));
        // A read once, then again.
        assert!(!m.read(0, 0));
        assert_eq!(m.pending, 2);
        assert!(m.read(1, 4));
        assert_eq!(m.pending, 1);
        assert!(!m.read(1, 4));
        assert_eq!(m.pending, 1);
        // Filing keeps the unread one.
        m.file_read();
        assert_eq!(
            m.entries.iter().map(|e| e.flags.filed).collect::<Vec<_>>(),
            vec![1, 1, 0]
        );
        // Deleting a read entry leaves the count; an unread one lowers it
        // once; a second delete changes nothing.
        m.delete(0);
        assert_eq!(m.pending, 1);
        m.delete(2);
        assert_eq!(m.pending, 0);
        m.delete(2);
        assert_eq!(m.pending, 0);
        // Deleted entries keep their slot and identity.
        assert_eq!(m.entries.len(), 3);
        assert!(m.retained(2));
        assert_eq!(m.append_plain(2), None);
        // A deleted entry is not pending even if the byte was set first.
        m.entries[0].flags = Flags {
            read: 0,
            popup_shown: 0,
            deleted: 1,
            filed: 0,
        };
        assert_eq!(m.pending_count(), 0);
    }

    #[test]
    fn popups_are_marked_on_every_automatic_definition() {
        let Some(data) = data() else {
            return;
        };
        let automatic: Vec<usize> = data
            .messages
            .iter()
            .enumerate()
            .filter(|(_, m)| m.automatic_popup == 1)
            .map(|(i, _)| i)
            .collect();
        assert_eq!(automatic.len(), 31);
        let ordinary = data
            .messages
            .iter()
            .position(|m| m.automatic_popup == 0)
            .unwrap();
        let mut m = Manager::default();
        m.append_plain(automatic[0]);
        m.append_plain(ordinary);
        m.append_plain(automatic[1]);
        m.mark_popups_shown(&data);
        assert_eq!(
            m.entries
                .iter()
                .map(|e| e.flags.popup_shown)
                .collect::<Vec<_>>(),
            vec![1, 0, 1]
        );
    }
}
