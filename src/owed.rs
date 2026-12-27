//! A car's model the heap refused to build again, owed until one is built
//! (ours, item 193). What the car is to wear is set before its model is made,
//! so a refused build leaves the old model on a car whose parts have moved
//! on: asked for again every frame it costs each frame two builds that fail,
//! and never asked for again it stays wrong until the next change.

use std::time::{Duration, Instant};

/// How long after a refusal the build is tried again: the streamer has made
/// room by then. Twice as long after each.
const FIRST_WAIT: Duration = Duration::from_secs(4);
/// The tries after which it is left to the next change of the car.
const MOST_TRIES: u32 = 5;

/// The build owed: none at first, and again once one is done.
#[derive(Clone, Copy, Debug, Default)]
pub struct Owed {
    again: Option<Instant>,
    tries: u32,
}

impl Owed {
    /// A build refused at `now`.
    pub fn refused(&mut self, now: Instant) {
        self.again =
            (self.tries < MOST_TRIES).then(|| now + FIRST_WAIT * 2u32.saturating_pow(self.tries));
        self.tries += 1;
    }

    /// A build done, or one that cannot be done for another reason.
    pub fn settled(&mut self) {
        *self = Self::default();
    }

    /// Whether the owed build's time has come.
    pub fn due(&self, now: Instant) -> bool {
        self.again.is_some_and(|again| now >= again)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tried again after 4, 8, 16, 32 and 64 s, then left; a build done in
    /// between ends it.
    #[test]
    fn a_refused_build_is_tried_again_and_not_for_ever() {
        let mut now = Instant::now();
        let mut owed = Owed::default();
        assert!(!owed.due(now));
        let mut waits = Vec::new();
        owed.refused(now);
        while owed.again.is_some() {
            let from = now;
            while !owed.due(now) {
                now += Duration::from_secs(1);
            }
            waits.push((now - from).as_secs());
            owed.refused(now);
        }
        assert_eq!(waits, [4, 8, 16, 32, 64]);
        assert!(!owed.due(now + Duration::from_secs(3600)));
        owed.refused(now);
        assert!(!owed.due(now + Duration::from_secs(3600)));
        owed.settled();
        owed.refused(now);
        assert!(owed.due(now + FIRST_WAIT));
        owed.settled();
        assert!(!owed.due(now + FIRST_WAIT));
    }
}
