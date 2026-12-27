//! Classification of region-prepare failures.
//!
//! The main loop drops its hibernating CPU regions and retries when a prepare
//! fails for lack of memory. In v27 that never happened: the check matched the
//! literal phrase "memory reserve failed", but the failure that actually
//! occurred reports "triangle reserve failed", so 35 allocation failures in a
//! row were treated as ordinary errors and the same region retried forever
//! until the run was abandoned.
//!
//! The prepare path builds these messages in thirteen places with four
//! different wordings. Matching one of them by hand is how the gap appeared,
//! so the test below pins every wording that exists.

/// Whether a region-prepare error means the allocator ran out, as opposed to
/// bad data or a missing record.
pub fn is_allocation_failure(error: &str) -> bool {
    // Every site wraps a `try_reserve` failure, whose own Display text is
    // "memory allocation failed...", and every wrapper says "reserve failed".
    // One that could not be refused says how much it asked
    // (`worker_guard::refused`), and a reservation's own words are
    // `heap_room::no_room`'s. A file read whole asks for its size and is
    // refused in `io::Error`'s words, or with the system's own number for it.
    error.contains("reserve failed")
        || error.contains("memory allocation failed")
        || (error.contains("memory allocation of ") && error.contains(" bytes failed"))
        || error.contains("no room in memory for ")
        || error.contains("out of memory")
        || error.contains("(os error 12)")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The message from the v27 hardware log that the old check missed.
    const V27_TRIANGLE_RESERVE: &str = "I32 triangle reserve failed count=169546 \
         bytes=14241864 source_mesh_triangles=72457 \
         error=memory allocation failed because the memory allocator returned an error";

    #[test]
    fn the_v27_failure_is_recognised() {
        assert!(is_allocation_failure(V27_TRIANGLE_RESERVE));
    }

    #[test]
    fn every_wording_the_prepare_path_produces_is_recognised() {
        for message in [
            "physics memory reserve failed count=1 bytes=2 error=x",
            "physics memory reserve failed additional=1 total=2 bytes=3 error=x",
            "physics reference memory reserve failed count=1 bytes=2 error=x",
            "record 1: physics index reserve failed count=1 bytes=2 error=x",
            "retained memory reserve failed kind=textured count=1 bytes=2 error=x",
            "retained memory reserve failed kind=colored count=1 bytes=2 error=x",
            "retained memory reserve failed kind=batches count=1 bytes=2 error=x",
            "retained bucket memory reserve failed triangles=1 error=x",
            "G37 triangle reserve failed count=1 bytes=2 source_mesh_triangles=3 error=x",
            "cooked output reserve failed: x",
            "cooked physics reserve failed: x",
            "cooked name reserve failed: x",
            "cooked reserve failed: x",
            "panicked: memory allocation of 929392 bytes failed",
            "no room in memory for 4096 KiB of the set",
            "CIVIC geometry read failed: out of memory",
            "MIATA texture read failed: Not enough space (os error 12)",
        ] {
            assert!(is_allocation_failure(message), "missed: {message}");
        }
    }

    /// `fs::read`'s own refusal, in the library's words today.
    #[test]
    fn a_file_the_heap_refuses_is_recognised() {
        let refused = std::io::Error::from(std::io::ErrorKind::OutOfMemory);
        assert!(is_allocation_failure(&format!("read failed: {refused}")));
        let missing = std::io::Error::from(std::io::ErrorKind::NotFound);
        assert!(!is_allocation_failure(&format!("read failed: {missing}")));
    }

    #[test]
    fn ordinary_failures_are_not_treated_as_memory_pressure() {
        // Dropping the hibernation cache would not help these, and doing it
        // would throw away good regions on a data error.
        for message in [
            "target record 131 missing",
            "world triangle index out of range",
            "cooked checksum mismatch AAAA!=BBBB",
            "cooked magic mismatch",
            "cooked schema/source mismatch",
            "Initial resident region produced no triangles.",
        ] {
            assert!(!is_allocation_failure(message), "false positive: {message}");
        }
    }
}
