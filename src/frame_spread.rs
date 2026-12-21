//! The frame times' spread over a window (ours), for the run log's
//! `frame_spread` line: the percentiles and the count of long frames, which
//! neither the samples' averaged frame rate nor the spike lines' worst
//! frames show. How often a frame misses 30 fps is what the eye reads as a
//! stutter.
//!
//! A histogram of [`BIN_MS`] bins up to [`BINS`] of them, the last bin
//! holding everything longer; nothing is allocated once it is made.

/// A bin's width.
pub const BIN_MS: f32 = 0.5;
/// The bins: 250 ms, the last everything past it.
pub const BINS: usize = 500;
/// The long frames counted exactly: past 30 fps (two vblanks and a margin),
/// past 20 fps (three) and a hitch.
pub const LONG_MS: [f32; 3] = [34.0, 51.0, 100.0];

#[derive(Clone)]
pub struct FrameSpread {
    bins: [u32; BINS],
    frames: u32,
    total_ms: f64,
    worst_ms: f32,
    long: [u32; LONG_MS.len()],
}

impl Default for FrameSpread {
    fn default() -> Self {
        Self {
            bins: [0; BINS],
            frames: 0,
            total_ms: 0.0,
            worst_ms: 0.0,
            long: [0; LONG_MS.len()],
        }
    }
}

impl FrameSpread {
    /// One frame of `ms`.
    pub fn add(&mut self, ms: f32) {
        let ms = if ms.is_finite() { ms.max(0.0) } else { 0.0 };
        let bin = ((ms / BIN_MS) as usize).min(BINS - 1);
        self.bins[bin] += 1;
        self.frames += 1;
        self.total_ms += f64::from(ms);
        self.worst_ms = self.worst_ms.max(ms);
        for (count, &limit) in self.long.iter_mut().zip(LONG_MS.iter()) {
            if ms > limit {
                *count += 1;
            }
        }
    }

    pub fn frames(&self) -> u32 {
        self.frames
    }

    /// The frame time that `share` (0 to 1) of the frames take at most: the
    /// upper edge of the bin the count reaches it in, the worst frame for
    /// the last bin.
    pub fn percentile(&self, share: f32) -> f32 {
        if self.frames == 0 {
            return 0.0;
        }
        let wanted = ((share.clamp(0.0, 1.0) * self.frames as f32).ceil() as u32).max(1);
        let mut seen = 0;
        for (bin, &count) in self.bins.iter().enumerate() {
            seen += count;
            if seen >= wanted {
                return if bin == BINS - 1 {
                    self.worst_ms
                } else {
                    ((bin + 1) as f32 * BIN_MS).min(self.worst_ms)
                };
            }
        }
        self.worst_ms
    }

    /// The line, and the window cleared for the next.
    pub fn take_line(&mut self) -> String {
        let line = self.line();
        *self = Self::default();
        line
    }

    pub fn line(&self) -> String {
        if self.frames == 0 {
            return "frames 0".to_string();
        }
        let mean = self.total_ms / f64::from(self.frames);
        let mut line = format!(
            "frames {} mean {mean:.1} ms ({:.1} fps) p50 {:.1} p90 {:.1} p99 {:.1} worst {:.1} ms",
            self.frames,
            1000.0 / mean.max(0.001),
            self.percentile(0.50),
            self.percentile(0.90),
            self.percentile(0.99),
            self.worst_ms,
        );
        for (count, limit) in self.long.iter().zip(LONG_MS.iter()) {
            line.push_str(&format!(
                ", over {limit:.0} ms {count} ({:.1}%)",
                100.0 * *count as f32 / self.frames as f32
            ));
        }
        line
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_spread_counts_the_long_frames_and_reads_its_percentiles() {
        let mut spread = FrameSpread::default();
        assert_eq!(spread.line(), "frames 0");
        for _ in 0..90 {
            spread.add(33.3);
        }
        for _ in 0..9 {
            spread.add(50.0);
        }
        spread.add(400.0);
        assert_eq!(spread.frames(), 100);
        assert!((spread.percentile(0.5) - 33.5).abs() < 0.01);
        assert!((spread.percentile(0.9) - 33.5).abs() < 0.01);
        assert!((spread.percentile(0.99) - 50.5).abs() < 0.01);
        assert_eq!(spread.percentile(1.0), 400.0);
        assert_eq!(spread.long, [10, 1, 1]);
        let line = spread.take_line();
        assert!(line.starts_with("frames 100 mean "), "{line}");
        assert!(line.contains("over 34 ms 10 (10.0%)"), "{line}");
        assert!(line.contains("worst 400.0 ms"), "{line}");
        assert_eq!(spread.frames(), 0);
        spread.add(f32::NAN);
        spread.add(-3.0);
        assert_eq!(spread.percentile(1.0), 0.0);
    }
}
