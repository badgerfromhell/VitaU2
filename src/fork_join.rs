//! A small fork-join on persistent helper threads (2026-12-03: traffic's
//! AI on the spare cores; ours, the original runs its traffic on one
//! thread). [`ForkJoin::run`] hands indices `0..count` to the calling thread
//! and to whichever helpers are awake, each index claimed once from a shared
//! counter, and returns when every claimed index is done.
//!
//! The caller never waits for a helper that has not started: a helper joins
//! a run under the lock, and once the caller has claimed the last index it
//! closes the run and waits only for the helpers that joined it. A helper
//! held off its core by other work leaves the whole run to the caller.
//!
//! A helper that has joined and is then held off its core is waited for,
//! index in hand, however long that takes: the Vita's scheduler is strict by
//! priority, and with the helpers under the record worker (v82 to v91.4) a
//! frame whose helper lost its core to a collision merge waited the merge
//! out, 20 to 400 ms (runs 0318 to 0430: 764 of the 2,038 windows with the
//! worker busy, 27 of the 3,344 with it idle; `frame_spike`'s `traffic` and
//! `world_end`). So the helpers must stand above everything that computes
//! for long on their cores, and [`ForkJoin::with_wait_hook`] tells the
//! platform when the caller is about to wait, to lift them over the rest
//! until it has them (the usual priority inheritance, by hand).
//!
//! The helpers are placed by the `start` hook (`main.rs` puts them on the
//! Vita's cores 1 and 2); the host runs the same code on its own threads,
//! so `cargo test --bin pcdrive` exercises it.

use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

/// How long the caller watches for the last helpers before it sleeps on
/// them: an index of traffic's is a few tens of microseconds, and the sleep,
/// the wake and the hook are kernel calls.
const WATCH: Duration = Duration::from_micros(80);

/// The helpers' stack, bytes: over what the deepest task takes, a racer's
/// whole step (`career_field`'s test races on it).
pub const HELPER_STACK: usize = 128 * 1024;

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
    /// `State::active` for the caller's watch, which takes no lock.
    joined: AtomicUsize,
    waits: Waits,
}

/// The caller's sleeps on its helpers since the last [`ForkJoin::take_waits`].
#[derive(Default)]
struct Waits {
    count: AtomicUsize,
    micros: AtomicUsize,
    worst: AtomicUsize,
}

/// What the helpers did for one kind of work: the indices they ran and the
/// caller's sleeps on them. One pool serves several kinds in a frame, so each
/// takes what has gathered as its runs end ([`Tally::take`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub helped: usize,
    pub waits: usize,
    wait_us: usize,
    worst_us: usize,
}

impl Tally {
    /// All `pool` counted since it was last taken, added to this one's.
    pub fn take(&mut self, pool: &ForkJoin) {
        let (waits, micros, worst) = pool.take_waits();
        self.helped += pool.take_helped();
        self.waits += waits;
        self.wait_us += micros;
        self.worst_us = self.worst_us.max(worst);
    }

    /// The sleeps over `frames` frames, for the run log.
    pub fn waited(&self, frames: usize) -> String {
        format!(
            "waited for them {} times, {:.2} ms a frame, worst {:.1} ms",
            self.waits,
            self.wait_us as f32 / 1000.0 / frames.max(1) as f32,
            self.worst_us as f32 / 1000.0
        )
    }
}

/// Called with `true` before the caller sleeps on helpers still at work and
/// with `false` once it has them.
type WaitHook = dyn Fn(bool) + Send + Sync;

pub struct ForkJoin {
    shared: Arc<Shared>,
    helpers: Vec<thread::JoinHandle<()>>,
    wait_hook: Option<Arc<WaitHook>>,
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
            joined: AtomicUsize::new(0),
            waits: Waits::default(),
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
            wait_hook: None,
        }
    }

    /// `hook(true)` before each sleep on helpers still at work, `hook(false)`
    /// after it; on the calling thread, no lock held.
    pub fn with_wait_hook(mut self, hook: Arc<WaitHook>) -> Self {
        self.wait_hook = Some(hook);
        self
    }

    /// Helper threads running.
    pub fn helpers(&self) -> usize {
        self.helpers.len()
    }

    /// Indices the helpers ran since the last call.
    pub fn take_helped(&self) -> usize {
        self.shared.helped.swap(0, Ordering::Relaxed)
    }

    /// The caller's sleeps on its helpers since the last call: how many,
    /// their microseconds together and the longest.
    pub fn take_waits(&self) -> (usize, usize, usize) {
        let waits = &self.shared.waits;
        (
            waits.count.swap(0, Ordering::Relaxed),
            waits.micros.swap(0, Ordering::Relaxed),
            waits.worst.swap(0, Ordering::Relaxed),
        )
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
        // Closed: no helper joins from here, so `joined` only falls.
        self.shared
            .state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .task = None;
        if self.shared.joined.load(Ordering::SeqCst) > 0 {
            self.wait_for_helpers();
        }
        if let Err(payload) = caught {
            panic::resume_unwind(payload);
        }
        if self.shared.panicked.swap(false, Ordering::SeqCst) {
            panic!("a fork-join helper's task panicked");
        }
    }

    /// Until every helper that joined is done: watched for [`WATCH`], then
    /// slept on with the hook told.
    fn wait_for_helpers(&self) {
        let started = Instant::now();
        while started.elapsed() < WATCH {
            for _ in 0..32 {
                if self.shared.joined.load(Ordering::SeqCst) == 0 {
                    return;
                }
                std::hint::spin_loop();
            }
        }
        if let Some(hook) = &self.wait_hook {
            hook(true);
        }
        {
            let mut state = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
            while state.active > 0 {
                state = self
                    .shared
                    .done
                    .wait(state)
                    .unwrap_or_else(|e| e.into_inner());
            }
        }
        if let Some(hook) = &self.wait_hook {
            hook(false);
        }
        let micros = started.elapsed().as_micros() as usize;
        let waits = &self.shared.waits;
        waits.count.fetch_add(1, Ordering::Relaxed);
        waits.micros.fetch_add(micros, Ordering::Relaxed);
        waits.worst.fetch_max(micros, Ordering::Relaxed);
    }

    /// `task(i, item)` on each of `items`, one thread to an item.
    pub fn each<T: Send>(&self, items: &mut [T], task: &(dyn Fn(usize, &mut T) + Sync)) {
        struct Items<T>(*mut T);
        // SAFETY: shared only for `run`, below, whose every index goes to
        // one thread, once: an item is one thread's alone, and `T: Send`
        // lets it be another's than the caller's.
        unsafe impl<T: Send> Sync for Items<T> {}
        let first = Items(items.as_mut_ptr());
        self.run(items.len(), &|at| {
            let first = &first;
            // SAFETY: `at` is under `items.len()`, and `run` returns, with
            // every index done, before `items`' borrow ends.
            task(at, unsafe { &mut *first.0.add(at) });
        });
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

/// A slice's items, each handed out once by its index, whichever thread asks:
/// for a task that changes its own item under a runner given as a closure
/// (`traffic::Runner`), where [`ForkJoin::each`] is not at hand.
pub struct Hands<'a, T> {
    first: *mut T,
    taken: Vec<AtomicBool>,
    items: std::marker::PhantomData<&'a mut [T]>,
}

// SAFETY: an item is given to one asker alone (`taken`), so it is one
// thread's, and `T: Send` lets it be another's than the owner's.
unsafe impl<T: Send> Sync for Hands<'_, T> {}

impl<'a, T: Send> Hands<'a, T> {
    pub fn new(items: &'a mut [T]) -> Self {
        Hands {
            first: items.as_mut_ptr(),
            taken: items.iter().map(|_| AtomicBool::new(false)).collect(),
            items: std::marker::PhantomData,
        }
    }

    /// Item `at`, to the first who asks for it; none after, or past the end.
    #[allow(clippy::mut_from_ref)]
    pub fn take(&self, at: usize) -> Option<&mut T> {
        if self.taken.get(at)?.swap(true, Ordering::AcqRel) {
            return None;
        }
        // SAFETY: under the slice's length, borrowed for `'a`, and given
        // once.
        Some(unsafe { &mut *self.first.add(at) })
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
            shared.joined.store(state.active, Ordering::SeqCst);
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
        shared.joined.store(state.active, Ordering::SeqCst);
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
    fn an_item_is_handed_out_once() {
        let mut items: Vec<usize> = (0..64).collect();
        let hands = Hands::new(&mut items);
        let pool = ForkJoin::new(2, 64 * 1024, Arc::new(|_| {}));
        pool.run(128, &|at| {
            // Every item asked for twice: one of the two gets it.
            if let Some(item) = hands.take(at / 2) {
                *item += 100;
            }
        });
        assert!(hands.take(3).is_none() && hands.take(64).is_none());
        drop(hands);
        assert!(items.iter().enumerate().all(|(at, &item)| item == at + 100));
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

    /// The caller sleeps only on helpers still at work past the watch, the
    /// hook told before and after each sleep, and every index is done.
    #[test]
    fn the_hook_brackets_each_sleep_on_the_helpers() {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let noted = Arc::clone(&calls);
        let pool =
            pool(2).with_wait_hook(Arc::new(move |waiting| noted.lock().unwrap().push(waiting)));
        let caller = thread::current().id();
        let ran = AtomicU32::new(0);
        for _ in 0..20 {
            // The helpers slow, the caller quick: it runs out first.
            pool.run(8, &|_| {
                let ms = if thread::current().id() == caller {
                    1
                } else {
                    4
                };
                thread::sleep(Duration::from_millis(ms));
                ran.fetch_add(1, Ordering::SeqCst);
            });
            assert_eq!(ran.swap(0, Ordering::SeqCst), 8);
        }
        let calls = calls.lock().unwrap();
        let (count, micros, worst) = pool.take_waits();
        assert!(count > 0, "never slept on a helper");
        assert_eq!(calls.len(), 2 * count);
        assert!(calls.chunks(2).all(|pair| pair == [true, false]));
        assert!(worst <= micros && worst >= WATCH.as_micros() as usize);
        assert_eq!(pool.take_waits(), (0, 0, 0));
    }

    /// Two kinds of work on one pool are each counted their own.
    #[test]
    fn each_kind_of_work_has_its_tally() {
        let pool = pool(2);
        let caller = thread::current().id();
        let (mut first, mut second) = (Tally::default(), Tally::default());
        let mut run = |count: usize, slow: bool| {
            let by_helpers = AtomicUsize::new(0);
            pool.run(count, &|_| {
                let ms = if thread::current().id() == caller {
                    1
                } else {
                    by_helpers.fetch_add(1, Ordering::SeqCst);
                    if slow {
                        5
                    } else {
                        1
                    }
                };
                thread::sleep(Duration::from_millis(ms));
            });
            by_helpers.into_inner()
        };
        let (mut of_first, mut of_second) = (0, 0);
        for _ in 0..10 {
            of_first += run(12, true);
            first.take(&pool);
            let before = first;
            of_second += run(5, false);
            second.take(&pool);
            first.take(&pool);
            assert_eq!(first, before);
        }
        assert_eq!((first.helped, second.helped), (of_first, of_second));
        assert!(first.waits > 0 && first.wait_us >= first.worst_us);
        assert!(first.waited(10).starts_with("waited for them "));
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
