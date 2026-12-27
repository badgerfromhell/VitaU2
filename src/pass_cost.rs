//! What each render pass costs the CPU, averaged over a window of frames
//! (item 62).
//!
//! Run 0043's city frames grew by about 5 ms of render time from run 0041's,
//! while the GPU's wait after a frame (`gpu_sync`) did not grow at all, so
//! the cost is in submitting the draws rather than in drawing them.
//! `world_submit_ms` in the sample line covers the opaque pass alone; this
//! covers every pass, and `main.rs` logs one `pass_cost` line per window
//! beside `gpu_sync`.
//!
//! The cull's stages come first: `world_cull_ms` was 9.6 ms of the same
//! frames and says nothing of what inside it grew. Their counts are what each
//! stage produced (visible batches, prop draws, corona quads, effect quads,
//! cutout batches sorted) rather than draws.
//!
//! It lives here rather than in `main.rs` so its arithmetic can be tested.

/// The cull's stages and then the passes of a frame, in the order they run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pass {
    /// Every resident batch against the view.
    Cull,
    /// The loose props and the animated parts.
    CullProps,
    /// The coronas and the light markers' flares.
    FlareBuild,
    /// The texture animations and the effects' particles.
    EffectStep,
    /// The cutout batches, far to near.
    CutoutSort,
    Sky,
    Backdrop,
    Opaque,
    /// The opaque world's light per vertex (item 60).
    Light,
    /// The headlamps' pool (item 57): its mesh built and its three draws.
    Headlight,
    Shadow,
    Car,
    Cutout,
    /// The car's lamps and the developer overlay.
    CarLights,
    /// The world's added materials.
    Blend,
    /// The world's effects: the original's particles come before its
    /// coronas (`0x5CAAD0`).
    Effects,
    /// The rain (N7): its step, its streaks' draw.
    Rain,
    /// Over Bright (item 57): the world's scene ended, the half-size chain
    /// and the display's scene begun again.
    Bloom,
    Flares,
    /// The status lines and SELECT's overlay, vita2d's text: a draw a glyph.
    Text,
    /// The original's gauges and the minimap.
    Hud,
    /// The menus and the notices.
    Overlay,
    /// `vita2d_end_drawing` and `vita2d_swap_buffers`.
    Present,
    /// The rearview mirror's scene (item 108): its cull and its draws.
    Mirror,
    /// The batches in view the preculler's masks hid (item 155), counted
    /// with the cull's time.
    Precull,
    /// A shop's floor reflection (item 65): the room and the car mirrored
    /// into the target, and the target added over the floor.
    Reflection,
    /// The car's environment cube (item 14, `car_envmap`): the faces the
    /// schedule redraws this frame, their cull and their draws.
    CarCube,
    /// The race intros' skinned actors (N68, item 157): their view gate,
    /// their skinning on the CPU and their draws.
    Actors,
    /// The city's glow in the sky (item 215, `horizon_fog`): its colours
    /// and its one draw.
    HorizonFog,
    /// The light trails' coronas (item 215, `light_trails`): their corners
    /// and their depths' codes; their draws into the target are in the
    /// bloom's time.
    LightTrails,
}

pub const PASS_COUNT: usize = 30;

impl Pass {
    pub const ALL: [Pass; PASS_COUNT] = [
        Pass::Cull,
        Pass::CullProps,
        Pass::FlareBuild,
        Pass::EffectStep,
        Pass::CutoutSort,
        Pass::Sky,
        Pass::Backdrop,
        Pass::Opaque,
        Pass::Light,
        Pass::Headlight,
        Pass::Shadow,
        Pass::Car,
        Pass::Cutout,
        Pass::CarLights,
        Pass::Blend,
        Pass::Effects,
        Pass::Rain,
        Pass::Bloom,
        Pass::Flares,
        Pass::Text,
        Pass::Hud,
        Pass::Overlay,
        Pass::Present,
        Pass::Mirror,
        Pass::Precull,
        Pass::Reflection,
        Pass::CarCube,
        Pass::Actors,
        Pass::HorizonFog,
        Pass::LightTrails,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Pass::Cull => "cull",
            Pass::CullProps => "cullprops",
            Pass::FlareBuild => "flarebuild",
            Pass::EffectStep => "effectstep",
            Pass::CutoutSort => "sort",
            Pass::Sky => "sky",
            Pass::Backdrop => "backdrop",
            Pass::Opaque => "opaque",
            Pass::Light => "light",
            Pass::Headlight => "headlight",
            Pass::Shadow => "shadow",
            Pass::Car => "car",
            Pass::Cutout => "cutout",
            Pass::CarLights => "carlights",
            Pass::Blend => "blend",
            Pass::Effects => "effects",
            Pass::Rain => "rain",
            Pass::Bloom => "bloom",
            Pass::Flares => "flares",
            Pass::Text => "text",
            Pass::Hud => "hud",
            Pass::Overlay => "overlay",
            Pass::Present => "present",
            Pass::Mirror => "mirror",
            Pass::Precull => "precull",
            Pass::Reflection => "reflection",
            Pass::CarCube => "carcube",
            Pass::Actors => "actors",
            Pass::HorizonFog => "horizonfog",
            Pass::LightTrails => "trails",
        }
    }
}

/// Draws and microseconds per pass, summed over the frames of a window.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PassCost {
    frames: u32,
    draws: [u64; PASS_COUNT],
    micros: [u64; PASS_COUNT],
}

impl PassCost {
    pub fn add(&mut self, pass: Pass, draws: usize, micros: u64) {
        let index = pass as usize;
        self.draws[index] = self.draws[index].saturating_add(draws as u64);
        self.micros[index] = self.micros[index].saturating_add(micros);
    }

    pub fn end_frame(&mut self) {
        self.frames = self.frames.saturating_add(1);
    }

    pub fn frames(&self) -> u32 {
        self.frames
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// A pass's mean draws and milliseconds a frame.
    pub fn per_frame(&self, pass: Pass) -> (f32, f32) {
        if self.frames == 0 {
            return (0.0, 0.0);
        }
        let frames = self.frames as f32;
        let index = pass as usize;
        (
            self.draws[index] as f32 / frames,
            self.micros[index] as f32 / frames / 1000.0,
        )
    }

    /// `frames N` and then, for each pass that drew or took time, its mean
    /// draws and milliseconds a frame and the microseconds a draw, and the
    /// whole frame's: `opaque 1850 6.12ms 3.31us`.
    pub fn line(&self) -> String {
        if self.frames == 0 {
            return "frames 0".to_string();
        }
        let mut parts = vec![format!("frames {}", self.frames)];
        let mut total_draws = 0.0f32;
        let mut total_ms = 0.0f32;
        for pass in Pass::ALL {
            let (draws, ms) = self.per_frame(pass);
            total_draws += draws;
            total_ms += ms;
            if draws < 0.05 && ms < 0.005 {
                continue;
            }
            parts.push(if draws >= 0.05 {
                format!(
                    "{} {:.0} {:.2}ms {:.2}us",
                    pass.label(),
                    draws,
                    ms,
                    ms * 1000.0 / draws
                )
            } else {
                format!("{} {:.2}ms", pass.label(), ms)
            });
        }
        parts.push(format!("total {:.0} {:.2}ms", total_draws, total_ms));
        parts.join(" | ")
    }
}

/// Where a frame's main-loop time goes outside its timed steps
/// (REPORT-cpu 2.13: about 6 ms a frame was in none of the physics, the
/// stream step and the render, 10.5 ms in a Bayview race): the frame's start
/// to the physics, the physics' end to the stream step, the stream step's
/// end to the render, and the render's end to the frame's sample.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FrameLaps {
    frames: u32,
    us: [u64; 4],
    most: [u64; 4],
}

/// The laps' names in the `frame_laps` line.
pub const LAP_NAMES: [&str; 4] = [
    "before_physics",
    "physics_to_stream",
    "stream_to_render",
    "after_render",
];

impl FrameLaps {
    /// One frame's four laps, microseconds.
    pub fn add(&mut self, laps_us: [u64; 4]) {
        self.frames += 1;
        for (k, lap) in laps_us.into_iter().enumerate() {
            self.us[k] += lap;
            self.most[k] = self.most[k].max(lap);
        }
    }

    /// Each lap's mean and longest over the window, milliseconds.
    pub fn line(&self) -> String {
        let mut line = format!("frames {}", self.frames);
        for (k, name) in LAP_NAMES.iter().enumerate() {
            let mean = if self.frames == 0 {
                0.0
            } else {
                self.us[k] as f64 / f64::from(self.frames) / 1000.0
            };
            line.push_str(&format!(
                " {name} {mean:.2} ({:.2})",
                self.most[k] as f64 / 1000.0
            ));
        }
        line
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

/// A window's slowest frame and its steps' notes (the push's group 54: the
/// block between the physics and the streaming, its `frame_spike`).
#[derive(Default)]
pub struct WorstFrame {
    ms: f32,
    notes: Vec<String>,
}

impl WorstFrame {
    /// A frame's milliseconds and notes; the notes are taken if it is the
    /// window's slowest yet.
    pub fn offer(&mut self, ms: f32, notes: &mut Vec<String>) {
        if ms > self.ms {
            self.ms = ms;
            self.notes = std::mem::take(notes);
        }
    }

    /// The window's slowest frame if over `over_ms`; the window starts
    /// again either way.
    pub fn take(&mut self, over_ms: f32) -> Option<(f32, Vec<String>)> {
        let worst = std::mem::take(self);
        (worst.ms > over_ms).then_some((worst.ms, worst.notes))
    }
}

/// The parts of the `stream_to_render` lap (item 62), in the order the frame
/// comes to them: named so a run log says which one a mean or a spike is.
pub const RENDER_STAGES: [&str; 13] = [
    "pose", "sound", "rules", "camera", "skids", "cull", "effects", "markers", "looks", "sort",
    "light", "car", "racers",
];

/// The parts of [`RENDER_STAGES`]' `sound`, the longest stage that never
/// changes with the scene (1.4 to 1.5 ms in every mode, runs 0434 to 0449),
/// in the order the frame comes to them: the engine's voice and the menus'
/// sounds; the damage and the car's banks; the contacts; the mix maps; the
/// reverb; the player's car; the world's placed sounds; the soundtrack; the
/// streams, the career's lines, the rain and the send.
pub const SOUND_PARTS: [&str; 9] = [
    "engine", "banks", "contacts", "mix", "reverb", "car", "world", "music", "streams",
];

/// A list of parts' milliseconds ([`RENDER_STAGES`], [`SOUND_PARTS`]): each
/// one's mean over the window, and the parts of the frame the lot took
/// longest in. No heap in the frame.
pub struct StageLaps<const N: usize> {
    names: &'static [&'static str; N],
    frames: u32,
    us: [u64; N],
    now: [u64; N],
    worst: [u64; N],
}

impl<const N: usize> StageLaps<N> {
    pub fn new(names: &'static [&'static str; N]) -> Self {
        Self {
            names,
            frames: 0,
            us: [0; N],
            now: [0; N],
            worst: [0; N],
        }
    }

    /// The frame's time in stage `stage`, more than once added together.
    pub fn add(&mut self, stage: usize, us: u64) {
        self.now[stage] += us;
    }

    /// The frame's end: kept whole if it is the window's longest yet.
    pub fn end_frame(&mut self) {
        self.frames += 1;
        for (sum, now) in self.us.iter_mut().zip(self.now) {
            *sum += now;
        }
        if self.now.iter().sum::<u64>() > self.worst.iter().sum::<u64>() {
            self.worst = self.now;
        }
        self.now = [0; N];
    }

    /// Each stage's mean, then the longest frame's stages of 1 ms and more.
    pub fn line(&self) -> String {
        let frames = f64::from(self.frames.max(1));
        let mut line = String::new();
        for (name, us) in self.names.iter().zip(self.us) {
            line.push_str(&format!("{name} {:.2} ", us as f64 / frames / 1000.0));
        }
        line.push_str(&format!(
            "| worst {:.1}:",
            self.worst.iter().sum::<u64>() as f64 / 1000.0
        ));
        for (name, us) in self.names.iter().zip(self.worst) {
            if us >= 1000 {
                line.push_str(&format!(" {name}={:.1}", us as f64 / 1000.0));
            }
        }
        line
    }

    pub fn clear(&mut self) {
        *self = Self::new(self.names);
    }
}

#[cfg(test)]
mod tests {
    /// The stages' means over the window and the longest frame's own parts,
    /// a stage marked twice in a frame counted once.
    #[test]
    fn the_stages_name_the_longest_frame() {
        let mut laps = StageLaps::new(&RENDER_STAGES);
        laps.add(1, 2_000);
        laps.add(5, 1_000);
        laps.add(5, 1_000);
        laps.end_frame();
        laps.add(1, 18_000);
        laps.add(5, 500);
        laps.end_frame();
        let line = laps.line();
        assert!(
            line.starts_with("pose 0.00 sound 10.00 rules 0.00"),
            "{line}"
        );
        assert!(line.contains(" cull 1.25 "), "{line}");
        assert!(line.ends_with("| worst 18.5: sound=18.0"), "{line}");
        laps.clear();
        assert!(laps.line().ends_with("| worst 0.0:"));
        let mut parts = StageLaps::new(&SOUND_PARTS);
        parts.add(3, 1_500);
        parts.end_frame();
        assert_eq!(
            parts.line(),
            "engine 0.00 banks 0.00 contacts 0.00 mix 1.50 reverb 0.00 car 0.00 \
             world 0.00 music 0.00 streams 0.00 | worst 1.5: mix=1.5"
        );
    }

    use super::*;

    /// The slowest frame keeps its notes, is given once over the bar, and a
    /// window under it gives nothing and starts again.
    #[test]
    fn the_worst_frame_keeps_its_notes() {
        let mut worst = WorstFrame::default();
        for (ms, note) in [(5.0, "a"), (30.0, "b"), (12.0, "c")] {
            let mut notes = vec![note.to_string()];
            worst.offer(ms, &mut notes);
        }
        assert_eq!(worst.take(20.0), Some((30.0, vec!["b".to_string()])));
        assert_eq!(worst.take(20.0), None);
        worst.offer(15.0, &mut vec!["d".to_string()]);
        assert_eq!(worst.take(20.0), None);
        worst.offer(16.0, &mut vec!["e".to_string()]);
        assert_eq!(worst.take(10.0), Some((16.0, vec!["e".to_string()])));
    }

    #[test]
    fn a_window_prints_each_pass_per_frame() {
        let mut cost = PassCost::default();
        for _ in 0..4 {
            cost.add(Pass::Opaque, 2000, 6_000);
            cost.add(Pass::Blend, 200, 1_000);
            cost.add(Pass::Present, 0, 200);
            cost.end_frame();
        }
        assert_eq!(cost.frames(), 4);
        assert_eq!(cost.per_frame(Pass::Opaque), (2000.0, 6.0));
        assert_eq!(
            cost.line(),
            "frames 4 | opaque 2000 6.00ms 3.00us | blend 200 1.00ms 5.00us \
             | present 0.20ms | total 2200 7.20ms"
        );
    }

    #[test]
    fn an_empty_window_says_so_and_clear_empties_it() {
        let mut cost = PassCost::default();
        assert_eq!(cost.line(), "frames 0");
        cost.add(Pass::Sky, 1, 30);
        cost.end_frame();
        cost.clear();
        assert_eq!(cost, PassCost::default());
    }

    #[test]
    fn the_laps_give_each_mean_and_longest() {
        let mut laps = FrameLaps::default();
        laps.add([1_000, 4_000, 500, 0]);
        laps.add([3_000, 2_000, 1_500, 0]);
        assert_eq!(
            laps.line(),
            "frames 2 before_physics 2.00 (3.00) physics_to_stream 3.00 (4.00) \
             stream_to_render 1.00 (1.50) after_render 0.00 (0.00)"
        );
        laps.clear();
        assert_eq!(laps, FrameLaps::default());
    }
}
