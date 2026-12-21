//! Draws the GPU library refused, kept per frame for the run log.
//!
//! libvita2d's `vita2d_draw_array` and `vita2d_draw_array_textured` ignore
//! what `sceGxmReserveVertexDefaultUniformBuffer` returns and write the
//! 16-float projection through the pointer it was meant to fill. A refused
//! reservation leaves that pointer as whatever its stack slot last held, and
//! `sceGxmSetUniformDataF` faults inside SceGxm. That is run 0036's crash, run
//! 0013's before it, and every data abort in that function among the core
//! dumps kept since 2026-08-30: 27 of them. Run 0013's is complete, and its
//! stack has the slot holding `0x3F800000`, the float 1.0, where the uniform
//! pointer should be.
//!
//! The runtime draws through `nfsu2_draw_array` and
//! `nfsu2_draw_array_textured` in `vita_texture_bridge.c` now, which check
//! both reservations and the draw and skip a refused draw. Why GXM refuses is
//! not known yet, and finding out is what this module is for: it keeps the
//! first refusal of a frame with its code, the call that refused, the pass
//! and how many draws the frame had tried before it, and [`RefusalLog`] turns
//! that into a run-log line without flooding the card if it happens every
//! frame.

/// Which call refused a draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefusedCall {
    VertexUniforms,
    FragmentUniforms,
    Draw,
}

impl RefusedCall {
    /// The bridge's `NFSU2_DRAW_*` number for the call, `None` for 0, drawn.
    pub fn from_bridge(call: u32) -> Option<Self> {
        match call {
            1 => Some(Self::VertexUniforms),
            2 => Some(Self::FragmentUniforms),
            3 => Some(Self::Draw),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::VertexUniforms => "vertex_uniforms",
            Self::FragmentUniforms => "fragment_uniforms",
            Self::Draw => "draw",
        }
    }
}

/// One refused draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub code: u32,
    pub call: RefusedCall,
    pub pass: &'static str,
    /// How many draws this frame had tried before this one.
    pub draw: usize,
}

/// One frame's draws: how many were tried, how many were refused, and the
/// first refusal.
#[derive(Clone, Debug, Default)]
pub struct DrawRefusals {
    attempts: usize,
    refused: usize,
    first: Option<Refusal>,
}

impl DrawRefusals {
    /// Counts a draw about to be tried and returns its place in the frame.
    pub fn attempt(&mut self) -> usize {
        self.attempts += 1;
        self.attempts - 1
    }

    /// Takes what the bridge returned for the draw `attempt` numbered, and
    /// says whether it was drawn. Anything but a zero result with no failed
    /// call is a refusal, and one the bridge did not name counts as the draw's.
    pub fn record(
        &mut self,
        result: i32,
        failed_call: u32,
        pass: &'static str,
        draw: usize,
    ) -> bool {
        if result == 0 && failed_call == 0 {
            return true;
        }
        self.refused += 1;
        if self.first.is_none() {
            self.first = Some(Refusal {
                code: result as u32,
                call: RefusedCall::from_bridge(failed_call).unwrap_or(RefusedCall::Draw),
                pass,
                draw,
            });
        }
        false
    }

    pub fn any(&self) -> bool {
        self.refused > 0
    }
}

/// Every frame with a refusal gets a line, up to this many.
const LOGGED_FRAMES: usize = 30;
/// Past that, one line for every this many such frames, carrying the totals.
const LOG_EVERY: usize = 300;

/// Totals over the run, and the throttle on the lines.
#[derive(Clone, Debug, Default)]
pub struct RefusalLog {
    frames: usize,
    refused: usize,
}

impl RefusalLog {
    /// The run-log line for a finished frame, when there is one to write.
    pub fn line(&mut self, frame: &DrawRefusals) -> Option<String> {
        let first = frame.first?;
        self.frames += 1;
        self.refused += frame.refused;
        if self.frames > LOGGED_FRAMES && (self.frames - LOGGED_FRAMES) % LOG_EVERY != 0 {
            return None;
        }
        Some(format!(
            "refused={} of={} code=0x{:08X} name={} call={} pass={} at_draw={} frames={} total={}",
            frame.refused,
            frame.attempts,
            first.code,
            gxm_error_name(first.code),
            first.call.name(),
            first.pass,
            first.draw,
            self.frames,
            self.refused,
        ))
    }
}

/// Frames in a row whose scene would not begin before the runtime starts
/// itself again where the save left it: half a second (ours).
pub const RECOVER_AFTER_FRAMES: usize = 30;
/// Changes to the context's memory logged in a run, at most.
const LOGGED_CONTEXT_CHANGES: usize = 8;

/// What a frame's scene says (item 86).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SceneEvent {
    /// A line for the run log.
    Log(String),
    /// The scene has not begun for [`RECOVER_AFTER_FRAMES`] frames: the
    /// runtime should start itself again. The line says why.
    Recover(String),
}

/// Item 86: each frame's scene, watched. Run 0070 switched the 240SX to the
/// Hummer and every draw of every later frame was refused
/// (`NOT_WITHIN_SCENE`) until the runtime died 48 s on: `vita2d_start_drawing`
/// begins a frame with `sceGxmBeginScene` and throws its result away, so the
/// log saw only the draws. The bridge wraps both scene calls now
/// (`nfsu2_take_scene_results`) and keeps a copy of the GXM context's memory,
/// which vita2d mallocs from the heap everything else shares
/// (`nfsu2_context_compare`), to catch a stray write into it. This turns both
/// into log lines, and a run of lost frames into a start again.
#[derive(Clone, Debug, Default)]
pub struct SceneWatch {
    streak: usize,
    lost_frames: usize,
    context_changes: usize,
    recovering: bool,
}

impl SceneWatch {
    /// One frame's `sceGxmBeginScene` and `sceGxmEndScene` results.
    pub fn frame(&mut self, begin: i32, end: i32) -> Option<SceneEvent> {
        if begin >= 0 && end >= 0 {
            if self.streak == 0 {
                return None;
            }
            let line = format!(
                "begins again after {} frames, lost {}",
                self.streak, self.lost_frames
            );
            self.streak = 0;
            return Some(SceneEvent::Log(line));
        }
        self.streak += 1;
        self.lost_frames += 1;
        let line = format!(
            "begin=0x{:08X} {} end=0x{:08X} {} streak={} lost={}",
            begin as u32,
            scene_code_name(begin),
            end as u32,
            scene_code_name(end),
            self.streak,
            self.lost_frames,
        );
        if self.streak >= RECOVER_AFTER_FRAMES && !self.recovering {
            self.recovering = true;
            return Some(SceneEvent::Recover(line));
        }
        (self.streak == 1 || self.streak % 60 == 0).then_some(SceneEvent::Log(line))
    }

    /// A change found in the context's memory where nothing but GXM should
    /// write it: `count` bytes, the first at `first`, and the 16 bytes from
    /// that line before and after.
    pub fn context_changed(
        &mut self,
        stage: &str,
        count: u32,
        first: u32,
        before: &[u8; 16],
        after: &[u8; 16],
    ) -> Option<String> {
        self.context_changes += 1;
        (self.context_changes <= LOGGED_CONTEXT_CHANGES).then(|| {
            format!(
                "{stage}: {count} bytes changed, first at +0x{first:03X}, line {} -> {}",
                hex(before),
                hex(after)
            )
        })
    }
}

/// Bytes as hex, two digits each.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect()
}

fn scene_code_name(code: i32) -> &'static str {
    if code >= 0 {
        "OK"
    } else {
        gxm_error_name(code as u32)
    }
}

/// The name `psp2/gxm.h` gives a code.
pub fn gxm_error_name(code: u32) -> &'static str {
    match code {
        0x805B_0000 => "UNINITIALIZED",
        0x805B_0002 => "OUT_OF_MEMORY",
        0x805B_0003 => "INVALID_VALUE",
        0x805B_0004 => "INVALID_POINTER",
        0x805B_0005 => "INVALID_ALIGNMENT",
        0x805B_0006 => "NOT_WITHIN_SCENE",
        0x805B_0007 => "WITHIN_SCENE",
        0x805B_0008 => "NULL_PROGRAM",
        0x805B_0009 => "UNSUPPORTED",
        0x805B_000B => "RESERVE_FAILED",
        0x805B_000D => "INVALID_INDEX_COUNT",
        0x805B_000E => "INVALID_POLYGON_MODE",
        0x805B_0011 => "UNIFORM_BUFFER_NOT_RESERVED",
        0x805B_0017 => "DRIVER",
        0x805B_0018 => "INVALID_TEXTURE",
        0x805B_0019 => "INVALID_TEXTURE_DATA_POINTER",
        // The bridge's own: reported as made, with no memory behind it.
        0xFFFF_FFFF => "EMPTY_RESERVATION",
        _ => "UNNAMED",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOT_WITHIN_SCENE: i32 = 0x805B_0006_u32 as i32;
    const RESERVE_FAILED: i32 = 0x805B_000B_u32 as i32;

    #[test]
    fn a_drawn_frame_has_nothing_to_say() {
        let mut frame = DrawRefusals::default();
        for _ in 0..3 {
            let draw = frame.attempt();
            assert!(frame.record(0, 0, "opaque", draw));
        }
        assert!(!frame.any());
        assert_eq!(RefusalLog::default().line(&frame), None);
    }

    #[test]
    fn the_first_refusal_is_the_one_kept() {
        let mut frame = DrawRefusals::default();
        let first = frame.attempt();
        assert!(frame.record(0, 0, "backdrop", first));
        let second = frame.attempt();
        assert!(!frame.record(RESERVE_FAILED, 1, "opaque", second));
        let third = frame.attempt();
        assert!(!frame.record(NOT_WITHIN_SCENE, 2, "blend", third));
        assert_eq!(frame.refused, 2);
        assert_eq!(
            frame.first,
            Some(Refusal {
                code: 0x805B_000B,
                call: RefusedCall::VertexUniforms,
                pass: "opaque",
                draw: 1,
            })
        );
        let line = RefusalLog::default().line(&frame).unwrap();
        assert_eq!(
            line,
            "refused=2 of=3 code=0x805B000B name=RESERVE_FAILED call=vertex_uniforms \
             pass=opaque at_draw=1 frames=1 total=2"
        );
        assert!(!line.contains(','), "the run log is a CSV");
    }

    #[test]
    fn an_empty_reservation_and_an_unnamed_call_are_still_refusals() {
        let mut frame = DrawRefusals::default();
        let draw = frame.attempt();
        assert!(!frame.record(-1, 2, "cutout", draw));
        assert_eq!(
            gxm_error_name(frame.first.unwrap().code),
            "EMPTY_RESERVATION"
        );
        let mut odd = DrawRefusals::default();
        let draw = odd.attempt();
        assert!(!odd.record(RESERVE_FAILED, 0, "frame", draw));
        assert_eq!(odd.first.unwrap().call, RefusedCall::Draw);
    }

    #[test]
    fn a_refusal_every_frame_does_not_flood_the_card() {
        let mut log = RefusalLog::default();
        let mut lines = 0;
        for _ in 0..(LOGGED_FRAMES + 3 * LOG_EVERY) {
            let mut frame = DrawRefusals::default();
            let draw = frame.attempt();
            frame.record(RESERVE_FAILED, 1, "opaque", draw);
            lines += usize::from(log.line(&frame).is_some());
        }
        assert_eq!(lines, LOGGED_FRAMES + 3);
        assert_eq!(log.refused, LOGGED_FRAMES + 3 * LOG_EVERY);
    }

    /// Run 0070's shape: a scene that never begins again says so on its
    /// first frame, asks for a start again once, and stays quiet between.
    #[test]
    fn a_lost_scene_is_logged_then_recovered_once() {
        const INVALID_POINTER: i32 = 0x805B_0004_u32 as i32;
        let mut watch = SceneWatch::default();
        assert_eq!(watch.frame(0, 0), None);
        let mut events = Vec::new();
        for _ in 0..(RECOVER_AFTER_FRAMES + 40) {
            if let Some(event) = watch.frame(INVALID_POINTER, NOT_WITHIN_SCENE) {
                events.push(event);
            }
        }
        assert_eq!(events.len(), 3, "{events:?}");
        assert!(matches!(&events[0], SceneEvent::Log(line)
            if line.starts_with("begin=0x805B0004 INVALID_POINTER end=0x805B0006 NOT_WITHIN_SCENE streak=1")));
        assert!(matches!(&events[1], SceneEvent::Recover(line) if line.contains("streak=30")));
        assert!(matches!(&events[2], SceneEvent::Log(line) if line.contains("streak=60")));
        assert_eq!(
            watch.frame(0, 0),
            Some(SceneEvent::Log(
                "begins again after 70 frames, lost 70".to_string()
            ))
        );
    }

    #[test]
    fn context_changes_are_logged_a_few_times() {
        let mut watch = SceneWatch::default();
        let lines = (0..20)
            .filter_map(|_| watch.context_changed("car load", 4, 0x1C4, &[0; 16], &[0xAB; 16]))
            .collect::<Vec<_>>();
        assert_eq!(lines.len(), LOGGED_CONTEXT_CHANGES);
        assert!(lines[0].starts_with("car load: 4 bytes changed, first at +0x1C4, line 0000"));
        assert!(lines[0].ends_with("ABABABABABABABABABABABABABABABAB"));
    }
}
