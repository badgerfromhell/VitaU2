//! The GPU's own time a scene and a frame (item 62, REPORT-gpu A1).
//!
//! Until now every GPU figure in the logs was an estimate: the CPU's wait in
//! `present`, or the 120-frame `sceGxmFinish` that made its own frame a
//! ~90 ms one. With Developer > Camera > GPU timer on, the scene wrapper in
//! `vita_texture_bridge.c` hands each scene that has no fragment
//! notification of its own one of ours, and a waiter thread stamps each as
//! the GPU writes it. A scene's time is its end less the later of the
//! previous scene's end and its own submission: the GPU's busy time while it
//! is the bottleneck, never the gaps it spends waiting for the CPU.
//!
//! Scenes are counted by their index in the frame (the frame's end is the
//! main loop's swap), which is the order the frame draws them in: the car's
//! cube faces and the mirror when they run, the world, Over Bright's seven,
//! the display.
//!
//! It lives here rather than in `main.rs` so its arithmetic can be tested.

/// The scene indices a frame keeps apart; later ones share the last.
pub const SCENES: usize = 24;

/// One window's numbers, as `nfsu2_gpu_timer_take` fills them.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GpuTimes {
    /// Frames timed, each closed when the next frame's first scene is.
    pub frames: u32,
    /// Scenes ended without our notification: the waiter's ring was full.
    pub ring_full: u32,
    /// Scenes that carried a fragment notification of their own.
    pub foreign: u32,
    /// The longest frame's GPU time, microseconds.
    pub frame_us_max: u32,
    /// The frames' summed GPU time, microseconds.
    pub frame_us_sum: u64,
    /// Scenes timed at each index.
    pub scenes: [u32; SCENES],
    /// Their summed GPU time, microseconds.
    pub scene_us: [u64; SCENES],
}

impl GpuTimes {
    /// The mean frame's GPU time, milliseconds.
    pub fn frame_ms(&self) -> f32 {
        if self.frames == 0 {
            return 0.0;
        }
        self.frame_us_sum as f32 / self.frames as f32 / 1000.0
    }

    /// The `gpu_scenes` line: the mean and longest frame, then each scene
    /// index's mean and how many frames drew it.
    pub fn line(&self) -> String {
        let mut line = format!(
            "frames {} mean {:.2} ms max {:.2} ms",
            self.frames,
            self.frame_ms(),
            self.frame_us_max as f32 / 1000.0
        );
        for (index, (&count, &us)) in self.scenes.iter().zip(&self.scene_us).enumerate() {
            if count == 0 {
                continue;
            }
            line.push_str(&format!(
                " s{index} {:.2}/{count}",
                us as f32 / count as f32 / 1000.0
            ));
        }
        if self.ring_full > 0 || self.foreign > 0 {
            line.push_str(&format!(
                " untimed ring_full {} foreign {}",
                self.ring_full, self.foreign
            ));
        }
        line
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_gives_each_drawn_index_its_mean() {
        let mut times = GpuTimes {
            frames: 4,
            frame_us_max: 40_000,
            frame_us_sum: 120_000,
            ..GpuTimes::default()
        };
        times.scenes[0] = 4;
        times.scene_us[0] = 100_000;
        times.scenes[2] = 2;
        times.scene_us[2] = 3_000;
        assert_eq!(
            times.line(),
            "frames 4 mean 30.00 ms max 40.00 ms s0 25.00/4 s2 1.50/2"
        );
    }

    #[test]
    fn untimed_scenes_are_named_and_no_frames_read_zero() {
        let times = GpuTimes {
            ring_full: 3,
            ..GpuTimes::default()
        };
        assert_eq!(times.frame_ms(), 0.0);
        assert_eq!(
            times.line(),
            "frames 0 mean 0.00 ms max 0.00 ms untimed ring_full 3 foreign 0"
        );
    }
}
