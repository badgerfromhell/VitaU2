//! Does a draw's vertex span lie inside the buffer it is drawn from?
//!
//! A retained batch names a vertex offset and count into a GPU allocation that
//! was filled over several frames. If that span ever leaves the allocation, the
//! pointer handed to `sceGxmSetVertexStream` walks off the end of a CDRAM
//! block, and the fault surfaces inside the graphics driver with nothing from
//! this codebase on the stack — which is the shape of the v32 crash dump.
//!
//! Correction, 2026-09-24: the v32 dump is not this. Its stack holds the float
//! 1.0 where vita2d's vertex uniform pointer should be: GXM refused the
//! reservation, vita2d ignored that, and the fault is the projection being
//! written through the stale slot. `draw_refusals` has it. This check stays,
//! because a span past the end of its buffer is still a draw worth refusing.
//!
//! The arithmetic is separated from the renderer so it can be tested: `main.rs`
//! only builds for the Vita target, where `#[test]` never runs.

/// Whether `count` vertices of `vertex_size` bytes starting at vertex `offset`
/// fit within a buffer of `buffer_bytes`.
///
/// Overflow is a failure rather than a wrap: a span that cannot be expressed is
/// not a span that can be drawn.
pub fn fits(offset: usize, count: usize, vertex_size: usize, buffer_bytes: usize) -> bool {
    offset
        .checked_add(count)
        .and_then(|end| end.checked_mul(vertex_size))
        .is_some_and(|end| end <= buffer_bytes)
}

#[cfg(test)]
mod tests {
    use super::fits;

    const TEXTURE_VERTEX: usize = 20;

    #[test]
    fn a_span_ending_exactly_at_the_buffer_end_is_allowed() {
        assert!(fits(90, 10, TEXTURE_VERTEX, 100 * TEXTURE_VERTEX));
    }

    #[test]
    fn a_span_ending_one_vertex_past_the_buffer_is_refused() {
        assert!(!fits(90, 11, TEXTURE_VERTEX, 100 * TEXTURE_VERTEX));
    }

    #[test]
    fn an_empty_batch_at_the_buffer_end_is_allowed() {
        assert!(fits(100, 0, TEXTURE_VERTEX, 100 * TEXTURE_VERTEX));
    }

    #[test]
    fn a_span_in_an_unallocated_buffer_is_refused() {
        assert!(!fits(0, 3, TEXTURE_VERTEX, 0));
    }

    #[test]
    fn an_offset_that_overflows_is_refused_rather_than_wrapping() {
        assert!(!fits(usize::MAX, 3, TEXTURE_VERTEX, 100));
        assert!(!fits(usize::MAX / 2, usize::MAX / 2, TEXTURE_VERTEX, 100));
    }
}
