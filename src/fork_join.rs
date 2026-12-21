//! A small fork-join on persistent helper threads (2026-12-03: traffic's
//! AI on the spare cores; ours, the original runs its traffic on one
//! thread). [`ForkJoin::run`] hands indices `0..count` to the calling thread
//! and to whichever helpers are awake, each index claimed once from a shared
//! counter, and returns when every claimed index is done.
//!
//! The caller never waits for a helper that has not started: a helper joins
//! a run under the lock, and once the caller has claimed the last index it
//! closes the run and waits only for the helpers that joined it. A helper
//! held off its core by other work leaves the whole run to the caller, so a
//! run is never slower than doing it alone by more than the lock's cost.
//!
//! The helpers are placed by the `start` hook (`main.rs` puts them on the
//! Vita's cores 1 and 2); the host runs the same code on its own threads,
//! so `cargo test --bin pcdrive` exercises it.

use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::thread;

type Task = dyn Fn(usize) + Sync;

/// The task's pointer with its lifetime erased. Sound because
/// [`ForkJoin::run`] clears it and waits for every helper that took it
/// before the borrow it came from ends.
#[derive(Clone, Copy)]
struct Erased(*const Task);

unsafe impl Send for Erased {}

struct State {
    generation: u64,
    task: Option<Erased>,
    count: usize,
    active: usize,
    quit: bool,
}

struct Shared {
    state: Mutex<State>,
    wake: Condvar,
    done: Condvar,
    next: AtomicUsize,
    helped: AtomicUsize,
    panicked: AtomicBool,
}

pub struct ForkJoin {
    shared: Arc<Shared>,
    helpers: Vec<thread::JoinHandle<()>>,
}

impl ForkJoin {
    /// `helpers` threads, each running `start(k)` first (its placement);
    /// fewer when the system refuses one. Zero runs everything in place.
    pub fn new(helpers: usize, stack: usize, start: Arc<dyn Fn(usize) + Send + Sync>) -> Self {
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                generation: 0,
                task: None,
                count: 0,
                active: 0,
                quit: false,
            }),
            wake: Condvar::new(),
            done: Condvar::new(),
            next: AtomicUsize::new(0),
            helped: AtomicUsize::new(0),
            panicked: AtomicBool::new(false),
        });
        let mut threads = Vec::new();
        for k in 0..helpers {
            let shared = Arc::clone(&shared);
            let start = Arc::clone(&start);
            let spawned = thread::Builder::new()
                .name(format!("fork-join-{k}"))
                .stack_size(stack)
                .spawn(move || {
                    start(k);
                    helper(&shared);
                });
            match spawned {
                Ok(handle) => threads.push(handle),
                Err(_) => break,
            }
        }
        Self {
            shared,
            helpers: threads,
        }
    }

    /// Helper threads running.
    pub fn helpers(&self) -> usize {
        self.helpers.len()
    }

    /// Indices the helpers ran since the last call.
    pub fn take_helped(&self) -> usize {
        self.shared.helped.swap(0, Ordering::Relaxed)
    }

    /// `task(i)` for every `i` in `0..count`, on this thread and the helpers;
    /// returns when all are done. A panic in a helper's task is raised here.
    pub fn run(&self, count: usize, task: &(dyn Fn(usize) + Sync)) {
        if self.helpers.is_empty() || count < 2 {
            (0..count).for_each(task);
            return;
        }
        // SAFETY: the pointer is cleared below, and every helper that took
        // it is waited for, before `task`'s borrow ends.
        let erased = Erased(unsafe {
            std::mem::transmute::<*const (dyn Fn(usize) + Sync + '_), *const Task>(task)
        });
        {
            let mut state = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
            self.shared.next.store(0, Ordering::SeqCst);
            state.task = Some(erased);
            state.count = count;
            state.generation = state.generation.wrapping_add(1);
            self.shared.wake.notify_all();
        }
        let caught = panic::catch_unwind(AssertUnwindSafe(|| claim(&self.shared, count, task)));
        {
            let mut state = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
            state.task = None;
            while state.active > 0 {
                state = self
                    .shared
                    .done
                    .wait(state)
                    .unwrap_or_else(|e| e.into_inner());
            }
        }
        if let Err(payload) = caught {
            panic::resume_unwind(payload);
        }
        if self.shared.panicked.swap(false, Ordering::SeqCst) {
            panic!("a fork-join helper's task panicked");
        }
    }

    /// `task(i)` for every `i` in `0..count`, collected in order.
    pub fn map<T: Send + Sync>(&self, count: usize, task: &(dyn Fn(usize) -> T + Sync)) -> Vec<T> {
        let slots: Vec<OnceLock<T>> = (0..count).map(|_| OnceLock::new()).collect();
        self.run(count, &|i| {
            let _ = slots[i].set(task(i));
        });
        slots
            .into_iter()
            .map(|slot| slot.into_inner().expect("every index ran"))
            .collect()
    }
}

impl Drop for ForkJoin {
    fn drop(&mut self) {
        {
            let mut state = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
            state.quit = true;
            self.shared.wake.notify_all();
        }
        for handle in self.helpers.drain(..) {
            let _ = handle.join();
        }
    }
}

/// Indices claimed from the shared counter until none is left; the count of
/// those run.
fn claim(shared: &Shared, count: usize, task: &(dyn Fn(usize) + Sync + '_)) -> usize {
    let mut ran = 0;
    loop {
        let i = shared.next.fetch_add(1, Ordering::SeqCst);
        if i >= count {
            return ran;
        }
        task(i);
        ran += 1;
    }
}

fn helper(shared: &Shared) {
    let mut seen = 0u64;
    loop {
        let (task, count) = {
            let mut state = shared.state.lock().unwrap_or_else(|e| e.into_inner());
            while state.generation == seen && !state.quit {
                state = shared.wake.wait(state).unwrap_or_else(|e| e.into_inner());
            }
            if state.quit {
                return;
            }
            seen = state.generation;
            let Some(task) = state.task else {
                continue;
            };
            state.active += 1;
            (task, state.count)
        };
        // SAFETY: the run that set the pointer waits for this helper
        // (`active`) before its borrow ends.
        let task: &Task = unsafe { &*task.0 };
        match panic::catch_unwind(AssertUnwindSafe(|| claim(shared, count, task))) {
            Ok(ran) => {
                shared.helped.fetch_add(ran, Ordering::Relaxed);
            }
            Err(_) => shared.panicked.store(true, Ordering::SeqCst),
        }
        let mut state = shared.state.lock().unwrap_or_else(|e| e.into_inner());
        state.active -= 1;
        if state.active == 0 {
            shared.done.notify_all();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU32;

    fn pool(helpers: usize) -> ForkJoin {
        ForkJoin::new(helpers, 64 * 1024, Arc::new(|_| {}))
    }

    #[test]
    fn every_index_runs_once_in_place_and_on_helpers() {
        for helpers in [0, 1, 2] {
            let pool = pool(helpers);
            for count in [0, 1, 2, 16, 200] {
                let hits: Vec<AtomicU32> = (0..count).map(|_| AtomicU32::new(0)).collect();
                for _ in 0..50 {
                    pool.run(count, &|i| {
                        hits[i].fetch_add(1, Ordering::Relaxed);
                    });
                }
                assert!(hits.iter().all(|hit| hit.load(Ordering::Relaxed) == 50));
            }
        }
    }

    #[test]
    fn map_keeps_the_order() {
        let pool = pool(2);
        let squares = pool.map(100, &|i| i * i);
        assert_eq!(squares, (0..100).map(|i| i * i).collect::<Vec<_>>());
    }

    #[test]
    fn helpers_take_part_of_a_slow_run() {
        let pool = pool(2);
        pool.take_helped();
        for _ in 0..20 {
            pool.run(8, &|_| thread::sleep(std::time::Duration::from_millis(2)));
        }
        assert!(pool.take_helped() > 0);
    }

    #[test]
    fn a_helpers_panic_reaches_the_caller() {
        let pool = pool(2);
        let result = panic::catch_unwind(AssertUnwindSafe(|| {
            pool.run(64, &|i| {
                thread::sleep(std::time::Duration::from_micros(200));
                if i == 40 {
                    panic!("index 40");
                }
            })
        }));
        assert!(result.is_err());
        // The pool still runs after it.
        let ran = AtomicU32::new(0);
        pool.run(10, &|_| {
            ran.fetch_add(1, Ordering::Relaxed);
        });
        assert_eq!(ran.load(Ordering::Relaxed), 10);
    }
}
