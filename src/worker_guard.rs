//! A worker thread's job whose panic is an answer (ours, item 193). The
//! build unwinds, so a panic ends its thread alone: a loader that died so
//! left the game waiting for a record, or a scene's sound, that nobody was
//! reading any more, with nothing on the screen to say so.
//!
//! So is an allocation the heap refuses inside one ([`refused`]): Rust ends
//! the game for it on whichever thread asks, and a record's load, a racer's
//! build or a shop's preview can be let go and asked again (runs 0438 and
//! 0449).

use std::cell::Cell;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicI32, AtomicU32, Ordering};
use std::sync::Mutex;
use std::time::Duration;

thread_local! {
    /// How many [`answer`]s this thread is inside.
    static WITHIN: Cell<u32> = const { Cell::new(0) };
}

/// The refusals being looked at now, on all threads.
static REFUSING: AtomicU32 = AtomicU32::new(0);
/// More than there are loaders: past it a refusal is one of its own making,
/// a thread's first look at [`WITHIN`] asking the heap for its place.
const REFUSING_MOST: u32 = 8;

/// One more [`answer`] on this thread until it is dropped, by a panic too.
struct Within;

impl Within {
    fn enter() -> Self {
        WITHIN.with(|within| within.set(within.get() + 1));
        Self
    }
}

impl Drop for Within {
    fn drop(&mut self) {
        WITHIN.with(|within| within.set(within.get() - 1));
    }
}

/// The allocation error hook's first call: `bytes` the heap refused, and
/// nobody can go on without. Inside an [`answer`] this is a panic, which the
/// answer reports in words `stream_errors::is_allocation_failure` knows;
/// anywhere else, and in a panic already under way, it returns and the game
/// ends as it did.
pub fn refused(bytes: usize) {
    if REFUSING.fetch_add(1, Ordering::SeqCst) >= REFUSING_MOST {
        return;
    }
    let within = WITHIN.try_with(Cell::get).unwrap_or(0) > 0 && !std::thread::panicking();
    REFUSING.fetch_sub(1, Ordering::SeqCst);
    if within {
        panic!("memory allocation of {bytes} bytes failed");
    }
}

/// The thread writing the game's last words, 0 for none yet.
static SPEAKER: AtomicI32 = AtomicI32::new(0);
/// Room for them, held from the start: a line or two made and written.
static WORDS: Mutex<Vec<u8>> = Mutex::new(Vec::new());
const WORDS_BYTES: usize = 32 * 1024;
/// How long another refused thread stands aside while they are written: its
/// return from the hook ends the game, the words with it.
const SPOKEN_WITHIN: Duration = Duration::from_secs(2);

/// The last words' room taken, once as the game starts.
pub fn keep_words() {
    if let Ok(mut words) = WORDS.lock() {
        let _ = words.try_reserve_exact(WORDS_BYTES);
    }
}

/// The allocation error hook's second call, where [`refused`] returned and
/// the game ends: whether `thread` (its id, not 0) is to say why, the room
/// for it let go. Making the words can be refused in its turn, which is the
/// hook again from inside itself: the answer is no then, at once, rather than
/// one hook inside another to the stack's end. Another thread refused at the
/// same moment gets its no once the words have had time to reach the card.
pub fn last_words(thread: i32) -> bool {
    match SPEAKER.compare_exchange(0, thread, Ordering::SeqCst, Ordering::SeqCst) {
        Ok(_) => {
            if let Ok(mut words) = WORDS.try_lock() {
                *words = Vec::new();
            }
            true
        }
        Err(speaker) => {
            if speaker != thread {
                std::thread::sleep(SPOKEN_WITHIN);
            }
            false
        }
    }
}

/// `job`'s own answer, or its panic as an error, the thread still there for
/// the next job. The panic's place is in the run log already, by the hook
/// (`vita_runlog::install_panic_hook`). What `job` was changing is as the
/// panic left it: the caller empties or drops it.
pub fn answer<T>(job: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    let _within = Within::enter();
    catch_unwind(AssertUnwindSafe(job)).unwrap_or_else(|panic| {
        let message = panic
            .downcast_ref::<&str>()
            .copied()
            .or_else(|| panic.downcast_ref::<String>().map(String::as_str))
            .unwrap_or("no message");
        Err(format!("panicked: {message}"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A job's answer, its error and its panic of either kind, one thread
    /// through them all.
    #[test]
    fn a_panic_is_an_answer() {
        let worker = std::thread::spawn(|| {
            let empty: Vec<u8> = Vec::new();
            [
                answer(|| Ok(1)),
                answer(|| Err("refused".to_string())),
                answer(|| panic!("a fixed message")),
                answer(|| Ok(i32::from(empty[std::hint::black_box(3)]))),
                answer(|| Ok(2)),
            ]
        });
        let answers = worker.join().expect("the thread lives on");
        assert_eq!(answers[0], Ok(1));
        assert_eq!(answers[1], Err("refused".to_string()));
        assert_eq!(answers[2], Err("panicked: a fixed message".to_string()));
        assert!(answers[3]
            .as_ref()
            .is_err_and(|error| error.starts_with("panicked: index out of bounds")));
        assert_eq!(answers[4], Ok(2));
    }

    /// A vector no heap can give, made as any is: inside an answer it is an
    /// allocation failure by the words the retries look for, however deep,
    /// and the thread goes on to its next job.
    #[test]
    fn a_refused_allocation_is_an_answer() {
        std::alloc::set_alloc_error_hook(|layout| refused(layout.size()));
        let worker = std::thread::spawn(|| {
            let bytes = std::hint::black_box(isize::MAX as usize / 2);
            // Kept from the optimiser, which may leave out an allocation
            // nothing reads.
            let huge = || Ok(std::hint::black_box(Vec::<u8>::with_capacity(bytes)).capacity());
            [
                answer(huge),
                answer(|| answer(huge).or_else(|_| huge())),
                answer(|| Ok(vec![1u8; 16].len())),
            ]
        });
        let answers = worker.join().expect("the thread lives on");
        std::alloc::take_alloc_error_hook();
        for refusal in &answers[..2] {
            let error = refusal.as_ref().expect_err("no heap has it");
            assert!(
                crate::stream_errors::is_allocation_failure(error),
                "{error}"
            );
        }
        assert_eq!(answers[2], Ok(16));
        assert_eq!(WITHIN.with(Cell::get), 0);
        // Outside an answer it only returns.
        refused(1);
    }

    /// The first refused thread says why the game ends; the same one refused
    /// again while it does is told no at once, and another waits first.
    #[test]
    fn the_last_words_are_said_once() {
        keep_words();
        assert!(WORDS.lock().unwrap().capacity() >= WORDS_BYTES);
        assert!(last_words(7));
        assert_eq!(WORDS.lock().unwrap().capacity(), 0);
        let started = std::time::Instant::now();
        assert!(!last_words(7));
        assert!(started.elapsed() < SPOKEN_WITHIN);
        assert!(!last_words(8));
        assert!(started.elapsed() >= SPOKEN_WITHIN);
        SPEAKER.store(0, Ordering::SeqCst);
    }
}
