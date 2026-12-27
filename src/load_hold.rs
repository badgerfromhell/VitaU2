//! A load on a worker let go part way (ours; items 160, 193). Free roam's
//! racers are made one at a time on a worker, 3 to 8 s each, and one under
//! way holds up to 20 MiB; asked only before and after a whole racer whether
//! it was still wanted, the worker carried it on beside a shop's set. The
//! worker's thread now carries the flag that says so, and each stage of a
//! car's load asks it here: `read`, `build` and the parts' build end at the
//! next stage once the flag is up.
//!
//! A thread that carries no flag, the main thread's and the showroom's, is
//! never let go.

use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

thread_local! {
    static HELD: RefCell<Option<Arc<AtomicBool>>> = const { RefCell::new(None) };
    static LET_GO: Cell<bool> = const { Cell::new(false) };
}

/// Loads on this thread let go from here on while `held` is up.
pub fn under(held: Arc<AtomicBool>) {
    HELD.with(|kept| *kept.borrow_mut() = Some(held));
}

/// Whether the load goes on. Once it does not, it has not for good, whatever
/// the flag does after ([`take_let_go`]): what was skipped stays skipped.
pub fn check() -> Result<(), String> {
    let held = HELD.with(|kept| {
        kept.borrow()
            .as_ref()
            .is_some_and(|held| held.load(Ordering::Acquire))
    });
    if held {
        LET_GO.with(|cell| cell.set(true));
    }
    if LET_GO.with(Cell::get) {
        Err("let go part way".to_string())
    } else {
        Ok(())
    }
}

/// Whether the load just ended was let go, the next one starting whole.
pub fn take_let_go() -> bool {
    LET_GO.with(|cell| cell.replace(false))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A thread with no flag loads on; under one, a load ends at the first
    /// stage that finds it up and stays ended though the flag drops, until
    /// the next load.
    #[test]
    fn a_load_let_go_stays_let_go() {
        std::thread::spawn(|| {
            assert_eq!(check(), Ok(()));
            let held = Arc::new(AtomicBool::new(false));
            under(Arc::clone(&held));
            assert_eq!(check(), Ok(()));
            assert!(!take_let_go());
            held.store(true, Ordering::Release);
            assert!(check().is_err());
            held.store(false, Ordering::Release);
            assert!(check().is_err());
            assert!(take_let_go());
            assert_eq!(check(), Ok(()));
            assert!(!take_let_go());
        })
        .join()
        .unwrap();
    }
}
