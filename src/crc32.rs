//! CRC-32 (IEEE 802.3, reflected, polynomial `0xEDB88320`) for the cooked
//! region cache.
//!
//! The original implementation processed one bit at a time: eight shift/xor
//! iterations per byte, no table. On the Vita's 333 MHz Cortex-A9 that is
//! roughly 25 cycles per byte. G37's cooked payload is about 18 MB, so
//! validating it cost around 1.4 s of solid CPU in a single uninterruptible
//! loop on the region-prepare worker, which starved the main thread. The v26
//! hardware log measured that as a 1,565 ms `stream_ms` stall on all eight
//! entries into G37 and on no other region.
//!
//! Slice-by-8 consumes eight bytes per iteration from a compile-time table
//! and lands near one cycle per byte.

/// `TABLE[0]` is the ordinary byte-wise CRC table. `TABLE[n][i]` is that
/// value advanced by `n` further zero bytes, which is what lets one iteration
/// retire eight input bytes.
const TABLE: [[u32; 256]; 8] = build_table();

const fn build_table() -> [[u32; 256]; 8] {
    let mut table = [[0u32; 256]; 8];

    let mut index = 0;
    while index < 256 {
        let mut crc = index as u32;
        let mut bit = 0;
        while bit < 8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
            bit += 1;
        }
        table[0][index] = crc;
        index += 1;
    }

    let mut slice = 1;
    while slice < 8 {
        let mut index = 0;
        while index < 256 {
            let previous = table[slice - 1][index];
            table[slice][index] = (previous >> 8) ^ table[0][(previous & 0xff) as usize];
            index += 1;
        }
        slice += 1;
    }

    table
}

/// Running CRC state, so a caller reading a cooked file in chunks can
/// checksum it as it arrives instead of making a second pass over the whole
/// payload.
#[derive(Clone, Copy, Debug)]
pub struct Crc32 {
    state: u32,
}

impl Default for Crc32 {
    fn default() -> Self {
        Self::new()
    }
}

impl Crc32 {
    pub const fn new() -> Self {
        Self { state: !0 }
    }

    pub fn update(&mut self, bytes: &[u8]) {
        let mut crc = self.state;
        let mut rest = bytes;

        while let Some((head, tail)) = rest.split_at_checked(8) {
            let low = u32::from_le_bytes([head[0], head[1], head[2], head[3]]) ^ crc;
            let high = u32::from_le_bytes([head[4], head[5], head[6], head[7]]);
            crc = TABLE[7][(low & 0xff) as usize]
                ^ TABLE[6][((low >> 8) & 0xff) as usize]
                ^ TABLE[5][((low >> 16) & 0xff) as usize]
                ^ TABLE[4][((low >> 24) & 0xff) as usize]
                ^ TABLE[3][(high & 0xff) as usize]
                ^ TABLE[2][((high >> 8) & 0xff) as usize]
                ^ TABLE[1][((high >> 16) & 0xff) as usize]
                ^ TABLE[0][((high >> 24) & 0xff) as usize];
            rest = tail;
        }

        for &byte in rest {
            crc = (crc >> 8) ^ TABLE[0][((crc ^ byte as u32) & 0xff) as usize];
        }

        self.state = crc;
    }

    pub fn finish(self) -> u32 {
        !self.state
    }
}

/// One-shot checksum over a complete buffer.
pub fn checksum(bytes: &[u8]) -> u32 {
    let mut crc = Crc32::new();
    crc.update(bytes);
    crc.finish()
}

/// The original bit-at-a-time implementation, kept only as the test oracle.
/// Every cooked file ever written used this, so the fast path must agree with
/// it exactly or existing caches would be rejected as corrupt.
#[cfg(test)]
fn reference_checksum(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &byte in bytes {
        crc ^= byte as u32;
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb8_8320u32 & (0u32.wrapping_sub(crc & 1)));
        }
    }
    !crc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_known_crc32_check_value() {
        // The standard CRC-32 check value for the ASCII string "123456789".
        assert_eq!(checksum(b"123456789"), 0xcbf4_3926);
    }

    #[test]
    fn an_empty_buffer_is_zero() {
        assert_eq!(checksum(b""), 0);
        assert_eq!(reference_checksum(b""), 0);
    }

    #[test]
    fn agrees_with_the_reference_at_every_length_across_a_block() {
        // Covers all eight tail remainders and several whole slice-by-8
        // iterations, which is where a slicing implementation goes wrong.
        let data: Vec<u8> = (0..300u32).map(|i| (i * 31 + 7) as u8).collect();
        for length in 0..=data.len() {
            assert_eq!(
                checksum(&data[..length]),
                reference_checksum(&data[..length]),
                "length {length}"
            );
        }
    }

    #[test]
    fn agrees_with_the_reference_on_a_large_payload() {
        let data: Vec<u8> = (0..100_003u32)
            .map(|i| (i ^ (i >> 5) ^ (i >> 11)) as u8)
            .collect();
        assert_eq!(checksum(&data), reference_checksum(&data));
    }

    #[test]
    fn chunked_updates_match_a_single_pass() {
        let data: Vec<u8> = (0..5_000u32).map(|i| (i * 17 + 3) as u8).collect();
        let expected = checksum(&data);
        // Deliberately awkward sizes: none is a multiple of 8, so almost every
        // chunk boundary lands mid-iteration.
        for chunk in [1usize, 3, 7, 9, 13, 255, 1021] {
            let mut crc = Crc32::new();
            for piece in data.chunks(chunk) {
                crc.update(piece);
            }
            assert_eq!(crc.finish(), expected, "chunk size {chunk}");
        }
    }

    #[test]
    fn a_single_flipped_bit_changes_the_checksum() {
        let mut data: Vec<u8> = (0..1_024u32).map(|i| i as u8).collect();
        let before = checksum(&data);
        data[512] ^= 0x01;
        assert_ne!(checksum(&data), before);
    }
}
