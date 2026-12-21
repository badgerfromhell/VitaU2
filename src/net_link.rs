//! A link between two peers over the wire (item 203): sequence numbers,
//! acks, reliable messages resent until acked and handed over in order,
//! the round trip, keepalive and silence.
//!
//! The original marks each of its 18 messages reliable or not and keeps a
//! peer alive with KEEPALIVE every second (`0x589550`); its transport is
//! EA's. This one is the usual design over UDP (Gaffer on Games,
//! "Reliability and Congestion Avoidance over UDP"): every datagram carries
//! its sequence and acks the 33 newest it has received; a reliable message
//! rides in every datagram sent while it is due (at most every
//! max(100 ms, 1.5 x RTT)) until one carrying it is acked; the receiver
//! hands reliable messages over in their order, once. Unreliable messages
//! (CARSPAM, CLOCKSYNC) go in the next datagram or not at all.
//!
//! Sans-IO: the caller gives it datagrams and the time and sends what
//! `poll` returns, so the same code runs on the Vita, in `netpeer` and in
//! the tests' simulated network.

use crate::net_wire::{self, Framed, Header, Message, HEADER_LEN, MAX_DATAGRAM, MAX_MESSAGES};
use std::collections::{BTreeMap, VecDeque};

/// A datagram at least this often, the original's keepalive (`0x589550`).
pub const KEEPALIVE_MS: f64 = 1000.0;
/// An ack owed goes out within this when there is nothing else to send.
pub const ACK_MS: f64 = 50.0;
/// The soonest a reliable message is resent.
pub const RESEND_MIN_MS: f64 = 100.0;
/// Reliable messages queued for one peer at most; past it the peer is
/// stuck and the session drops it.
pub const MAX_RELIABLE: usize = 64;
/// Datagrams remembered for their acks.
const SENT_HISTORY: usize = 256;
/// Reliable messages held past a gap at most. A datagram carrying one
/// further ahead is dropped unacked, so its sender resends it once the gap
/// has closed: acking it unheld would lose it.
const HOLD_WINDOW: u16 = 256;

/// Whether sequence `a` is newer than `b`, across the wrap.
pub fn newer(a: u16, b: u16) -> bool {
    (a.wrapping_sub(b) as i16) > 0
}

struct Sent {
    seq: u16,
    at_ms: f64,
    reliable: Vec<u16>,
    acked: bool,
}

struct Pending {
    id: u16,
    message: Message,
    sent_ms: Option<f64>,
}

/// The reliable queue is full: the peer has acked nothing for too long.
#[derive(Debug, PartialEq, Eq)]
pub struct Stuck;

pub struct Link {
    /// The session key every datagram of this link carries.
    pub key: u32,
    /// This side's slot, in every header.
    pub slot: u8,
    next_seq: u16,
    received: Option<u16>,
    received_bits: u32,
    ack_owed: bool,
    sent: VecDeque<Sent>,
    next_reliable: u16,
    outbox: VecDeque<Pending>,
    unreliable: Vec<Message>,
    next_delivery: u16,
    held: BTreeMap<u16, Message>,
    rtt_ms: Option<f64>,
    loss: f64,
    last_heard_ms: f64,
    last_sent_ms: f64,
    pub packets_sent: u64,
    pub packets_received: u64,
    pub packets_lost: u64,
    /// Unreliable messages that did not fit a datagram.
    pub dropped: u64,
    /// Datagrams dropped for a reliable message past the hold window.
    pub refused: u64,
}

impl Link {
    pub fn new(key: u32, slot: u8, now_ms: f64) -> Self {
        Link {
            key,
            slot,
            // From 1: a peer that has received nothing acks 0, which names
            // no datagram of ours until the wrap, long after it has.
            next_seq: 1,
            received: None,
            received_bits: 0,
            ack_owed: false,
            sent: VecDeque::new(),
            next_reliable: 0,
            outbox: VecDeque::new(),
            unreliable: Vec::new(),
            next_delivery: 0,
            held: BTreeMap::new(),
            rtt_ms: None,
            loss: 0.0,
            last_heard_ms: now_ms,
            last_sent_ms: f64::NEG_INFINITY,
            packets_sent: 0,
            packets_received: 0,
            packets_lost: 0,
            dropped: 0,
            refused: 0,
        }
    }

    pub fn send_reliable(&mut self, message: Message) -> Result<(), Stuck> {
        if self.outbox.len() >= MAX_RELIABLE {
            return Err(Stuck);
        }
        self.outbox.push_back(Pending {
            id: self.next_reliable,
            message,
            sent_ms: None,
        });
        self.next_reliable = self.next_reliable.wrapping_add(1);
        Ok(())
    }

    /// Goes in the next datagram, or nowhere.
    pub fn send(&mut self, message: Message) {
        self.unreliable.push(message);
    }

    /// The smoothed round trip, once a datagram has been acked.
    pub fn rtt_ms(&self) -> Option<f64> {
        self.rtt_ms
    }

    /// The share of datagrams lost lately, 0..1.
    pub fn loss(&self) -> f64 {
        self.loss
    }

    pub fn silent_ms(&self, now_ms: f64) -> f64 {
        now_ms - self.last_heard_ms
    }

    /// Reliable messages not yet acked.
    pub fn unacked(&self) -> usize {
        self.outbox.len()
    }

    fn resend_ms(&self) -> f64 {
        self.rtt_ms
            .map_or(RESEND_MIN_MS * 2.0, |rtt| (rtt * 1.5).max(RESEND_MIN_MS))
    }

    /// A datagram of this link's, already decoded and its key checked by
    /// the caller. Returns the messages to act on: unreliable at once,
    /// reliable in their order, each once.
    pub fn receive(&mut self, header: &Header, messages: Vec<Framed>, now_ms: f64) -> Vec<Message> {
        let next = self.next_delivery;
        let beyond = |f: &Framed| {
            f.reliable.is_some_and(|id| {
                let ahead = id.wrapping_sub(next);
                (HOLD_WINDOW..0x8000).contains(&ahead)
            })
        };
        if messages.iter().any(beyond) {
            self.refused += 1;
            return Vec::new();
        }
        // Where it falls among those received.
        match self.received {
            None => {
                self.received = Some(header.seq);
                self.received_bits = 0;
            }
            Some(newest) if newer(header.seq, newest) => {
                let shift = u32::from(header.seq.wrapping_sub(newest));
                self.received_bits = if shift > 32 {
                    0
                } else {
                    ((u64::from(self.received_bits) << shift) | (1u64 << (shift - 1))) as u32
                };
                self.received = Some(header.seq);
            }
            Some(newest) => {
                let back = u32::from(newest.wrapping_sub(header.seq));
                let duplicate =
                    back == 0 || (back <= 32 && self.received_bits & (1 << (back - 1)) != 0);
                if duplicate {
                    return Vec::new();
                }
                if back <= 32 {
                    self.received_bits |= 1 << (back - 1);
                }
            }
        }
        self.packets_received += 1;
        self.ack_owed = true;
        self.last_heard_ms = now_ms;
        self.take_acks(header, now_ms);

        let mut out = Vec::new();
        for framed in messages {
            match framed.reliable {
                None => out.push(framed.message),
                Some(id) => {
                    // Behind: delivered already, a resend whose ack was lost.
                    if id.wrapping_sub(self.next_delivery) < HOLD_WINDOW {
                        self.held.entry(id).or_insert(framed.message);
                    }
                }
            }
        }
        while let Some(message) = self.held.remove(&self.next_delivery) {
            out.push(message);
            self.next_delivery = self.next_delivery.wrapping_add(1);
        }
        out
    }

    fn take_acks(&mut self, header: &Header, now_ms: f64) {
        let mut acked_ids = Vec::new();
        for sent in self.sent.iter_mut().filter(|s| !s.acked) {
            let back = header.ack.wrapping_sub(sent.seq);
            let acked =
                back == 0 || (1..=32).contains(&back) && header.ack_bits & (1 << (back - 1)) != 0;
            if acked {
                sent.acked = true;
                let sample = now_ms - sent.at_ms;
                self.rtt_ms = Some(
                    self.rtt_ms
                        .map_or(sample, |rtt| rtt + (sample - rtt) * 0.125),
                );
                self.loss *= 0.98;
                acked_ids.extend_from_slice(&sent.reliable);
            }
        }
        if !acked_ids.is_empty() {
            self.outbox.retain(|p| !acked_ids.contains(&p.id));
        }
        // Past the ack window: lost if never acked.
        while let Some(front) = self.sent.front() {
            let too_old =
                newer(header.ack, front.seq.wrapping_add(32)) || self.sent.len() > SENT_HISTORY;
            if !too_old {
                break;
            }
            let front = self.sent.pop_front().unwrap();
            if !front.acked {
                self.packets_lost += 1;
                self.loss = self.loss * 0.98 + 0.02;
            }
        }
    }

    /// The datagram to send now, if any is due: queued messages, reliable
    /// ones due again, an owed ack, or the keepalive.
    pub fn poll(&mut self, now_ms: f64) -> Option<Vec<u8>> {
        let resend = self.resend_ms();
        let mut room = MAX_DATAGRAM - HEADER_LEN;
        let mut framed = Vec::new();
        let mut reliable_ids = Vec::new();
        for pending in self.outbox.iter_mut() {
            let due = pending.sent_ms.map_or(true, |at| now_ms - at >= resend);
            if !due {
                continue;
            }
            let f = Framed {
                reliable: Some(pending.id),
                message: pending.message.clone(),
            };
            let len = net_wire::framed_len(&f);
            if len > room || framed.len() == MAX_MESSAGES {
                break;
            }
            room -= len;
            pending.sent_ms = Some(now_ms);
            reliable_ids.push(pending.id);
            framed.push(f);
        }
        for message in self.unreliable.drain(..) {
            let f = Framed {
                reliable: None,
                message,
            };
            let len = net_wire::framed_len(&f);
            if len > room || framed.len() == MAX_MESSAGES {
                self.dropped += 1;
                continue;
            }
            room -= len;
            framed.push(f);
        }
        let quiet = now_ms - self.last_sent_ms;
        if framed.is_empty() {
            if quiet >= KEEPALIVE_MS {
                framed.push(Framed {
                    reliable: None,
                    message: Message::KeepAlive,
                });
            } else if !(self.ack_owed && quiet >= ACK_MS) {
                return None;
            }
        }
        let header = Header {
            key: self.key,
            slot: self.slot,
            seq: self.next_seq,
            ack: self.received.unwrap_or(0),
            ack_bits: self.received_bits,
        };
        self.sent.push_back(Sent {
            seq: self.next_seq,
            at_ms: now_ms,
            reliable: reliable_ids,
            acked: false,
        });
        self.next_seq = self.next_seq.wrapping_add(1);
        self.ack_owed = false;
        self.last_sent_ms = now_ms;
        self.packets_sent += 1;
        Some(net_wire::encode_packet(&header, &framed, 0))
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A small deterministic random source for the simulated network.
    pub struct Rng(pub u64);
    impl Rng {
        pub fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
        pub fn chance(&mut self, p: f64) -> bool {
            (self.next() % 1_000_000) as f64 / 1_000_000.0 < p
        }
        pub fn uniform(&mut self, lo: f64, hi: f64) -> f64 {
            lo + (hi - lo) * (self.next() % 1_000_000) as f64 / 1_000_000.0
        }
    }

    /// One direction of a lossy, jittery, duplicating network.
    pub struct Net {
        pub in_flight: Vec<(f64, Vec<u8>)>,
        pub latency_ms: f64,
        pub jitter_ms: f64,
        pub loss: f64,
        pub duplicate: f64,
    }
    impl Net {
        pub fn new(latency_ms: f64, jitter_ms: f64, loss: f64, duplicate: f64) -> Self {
            Net {
                in_flight: Vec::new(),
                latency_ms,
                jitter_ms,
                loss,
                duplicate,
            }
        }
        pub fn send(&mut self, rng: &mut Rng, now_ms: f64, bytes: Vec<u8>) {
            let copies = if rng.chance(self.duplicate) { 2 } else { 1 };
            for _ in 0..copies {
                if !rng.chance(self.loss) {
                    let at = now_ms + self.latency_ms + rng.uniform(0.0, self.jitter_ms);
                    self.in_flight.push((at, bytes.clone()));
                }
            }
        }
        pub fn arrived(&mut self, now_ms: f64) -> Vec<Vec<u8>> {
            let (due, later): (Vec<_>, Vec<_>) =
                self.in_flight.drain(..).partition(|(at, _)| *at <= now_ms);
            self.in_flight = later;
            due.into_iter().map(|(_, bytes)| bytes).collect()
        }
    }

    fn deliver(link: &mut Link, bytes: &[u8], now_ms: f64) -> Vec<Message> {
        let (header, messages) = net_wire::decode_packet(bytes).expect("a link's datagram reads");
        assert_eq!(header.key, link.key);
        link.receive(&header, messages, now_ms)
    }

    /// Runs two links for `ms`, `a` sending `count` reliable messages (one
    /// every 10 ms) and an unreliable one every 50 ms; returns what `b`
    /// got, reliable in order, and both links.
    fn exchange(
        count: u32,
        ms: f64,
        there: Net,
        back: Net,
        seed: u64,
    ) -> (Vec<u32>, usize, Link, Link) {
        let mut rng = Rng(seed);
        let (mut there, mut back) = (there, back);
        let mut a = Link::new(7, 0, 0.0);
        let mut b = Link::new(7, 1, 0.0);
        let mut got = Vec::new();
        let mut unreliable = 0;
        let mut sent = 0u32;
        let mut now = 0.0;
        while now < ms {
            if sent < count && now >= f64::from(sent) * 10.0 {
                if a.send_reliable(Message::ClockSync {
                    client_ms: sent,
                    host_ms: 0,
                })
                .is_ok()
                {
                    sent += 1;
                }
            }
            if (now as u64) % 50 == 0 {
                a.send(Message::KeepAlive);
            }
            if let Some(bytes) = a.poll(now) {
                there.send(&mut rng, now, bytes);
            }
            if let Some(bytes) = b.poll(now) {
                back.send(&mut rng, now, bytes);
            }
            for bytes in there.arrived(now) {
                for message in deliver(&mut b, &bytes, now) {
                    match message {
                        Message::ClockSync { client_ms, .. } => got.push(client_ms),
                        Message::KeepAlive => unreliable += 1,
                        other => panic!("{other:?}"),
                    }
                }
            }
            for bytes in back.arrived(now) {
                deliver(&mut a, &bytes, now);
            }
            now += 5.0;
        }
        (got, unreliable, a, b)
    }

    /// A clean line: everything once, in order, and the round trip read.
    #[test]
    fn a_clean_line_delivers_in_order() {
        let (got, _, a, _) = exchange(
            500,
            8_000.0,
            Net::new(40.0, 0.0, 0.0, 0.0),
            Net::new(40.0, 0.0, 0.0, 0.0),
            1,
        );
        assert_eq!(got, (0..500).collect::<Vec<_>>());
        let rtt = a.rtt_ms().unwrap();
        assert!((80.0..=135.0).contains(&rtt), "{rtt}");
        assert_eq!(a.packets_lost, 0);
        assert_eq!(a.unacked(), 0);
    }

    /// A bad line: a quarter lost, a tenth doubled, 60 ms of jitter
    /// reordering them. Every reliable message still arrives once, in
    /// order.
    #[test]
    fn a_bad_line_still_delivers_each_once_in_order() {
        for seed in 1..=8 {
            let (got, unreliable, a, _) = exchange(
                400,
                30_000.0,
                Net::new(30.0, 60.0, 0.25, 0.1),
                Net::new(30.0, 60.0, 0.25, 0.1),
                seed * 7919,
            );
            assert_eq!(got, (0..400).collect::<Vec<_>>(), "seed {seed}");
            assert!(unreliable > 0);
            assert!(a.packets_lost > 0);
            assert!((0.05..0.6).contains(&a.loss()), "{}", a.loss());
            assert_eq!(a.unacked(), 0);
        }
    }

    /// Past 65,536 datagrams the sequence wraps without a false ack or a
    /// lost message.
    #[test]
    fn the_sequence_wraps() {
        let mut rng = Rng(3);
        let mut there = Net::new(10.0, 0.0, 0.05, 0.0);
        let mut back = Net::new(10.0, 0.0, 0.05, 0.0);
        let mut a = Link::new(1, 0, 0.0);
        let mut b = Link::new(1, 1, 0.0);
        let mut got = Vec::new();
        let mut now = 0.0;
        let mut sent = 0u32;
        while a.packets_sent < 70_000 || a.unacked() > 0 {
            if a.packets_sent % 100 == 0 && a.unacked() < 8 && a.packets_sent < 70_000 {
                a.send_reliable(Message::ClockSync {
                    client_ms: sent,
                    host_ms: 0,
                })
                .unwrap();
                sent += 1;
            }
            a.send(Message::KeepAlive);
            if let Some(bytes) = a.poll(now) {
                there.send(&mut rng, now, bytes);
            }
            if let Some(bytes) = b.poll(now) {
                back.send(&mut rng, now, bytes);
            }
            for bytes in there.arrived(now) {
                for m in deliver(&mut b, &bytes, now) {
                    if let Message::ClockSync { client_ms, .. } = m {
                        got.push(client_ms);
                    }
                }
            }
            for bytes in back.arrived(now) {
                deliver(&mut a, &bytes, now);
            }
            now += 5.0;
        }
        assert!(a.packets_sent > 65_536);
        assert_eq!(got, (0..sent).collect::<Vec<_>>());
    }

    /// A quiet link still sends its keepalive every second; a peer that
    /// stops is heard to be silent.
    #[test]
    fn keepalive_and_silence() {
        let mut a = Link::new(1, 0, 0.0);
        let mut b = Link::new(1, 1, 0.0);
        let mut sends = 0;
        let mut now = 0.0;
        while now <= 10_000.0 {
            if let Some(bytes) = a.poll(now) {
                sends += 1;
                deliver(&mut b, &bytes, now);
            }
            now += 5.0;
        }
        assert_eq!(sends, 11);
        assert!(b.silent_ms(now) < 1_000.0);
        assert!(a.silent_ms(now) > 9_000.0);
    }

    /// A peer that never acks fills the reliable queue and is stuck.
    #[test]
    fn a_peer_that_never_acks_is_stuck() {
        let mut a = Link::new(1, 0, 0.0);
        for i in 0..MAX_RELIABLE {
            a.send_reliable(Message::ClientQuit { reason: i as u8 })
                .unwrap();
        }
        assert_eq!(a.send_reliable(Message::KeepAlive), Err(Stuck));
    }

    /// A datagram's acks name the 33 newest received.
    #[test]
    fn the_ack_bits_name_what_arrived() {
        let mut b = Link::new(1, 1, 0.0);
        for seq in [1u16, 2, 4, 7] {
            let header = Header {
                key: 1,
                slot: 0,
                seq,
                ..Header::default()
            };
            b.receive(&header, Vec::new(), 0.0);
        }
        // A duplicate and an old one change nothing.
        b.receive(
            &Header {
                key: 1,
                seq: 4,
                ..Header::default()
            },
            Vec::new(),
            0.0,
        );
        let bytes = b.poll(100.0).unwrap();
        let (header, _) = net_wire::decode_packet(&bytes).unwrap();
        assert_eq!(header.ack, 7);
        // 6 no, 5 no, 4 yes, 3 no, 2 yes, 1 yes.
        assert_eq!(header.ack_bits, 0b110100);
        assert_eq!(b.packets_received, 4);
    }
}
