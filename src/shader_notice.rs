//! The shader compiler's notice (ours, `RELEASE_PLAN.md` part C.2, a
//! request of 2026-12-09): when a program of the runtime's own
//! (`shader_programs`) is neither kept on the card nor compiled because the
//! system's compiler, `libshacccg.suprx`, is missing or will not load, the
//! player is told once at a start of the game's own, over the main menu,
//! what it is, what is left out and how to get it. X or CIRCLE closes it,
//! and the game goes on without those programs, as before.
//!
//! The steps are the setup's README's ("What the Vita needs",
//! `setup/src/notes.rs`), in the same words.

/// Where the runtime looks for the compiler, in order (`vita_shaders.c`).
pub const COMPILER_PATHS: [&str; 2] = [
    "ur0:data/libshacccg.suprx",
    "ur0:data/external/libshacccg.suprx",
];

/// Why the programs are missing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Why {
    /// No compiler at either path.
    Missing,
    /// A file at `path` that the system would not load (a bad extraction):
    /// `sceKernelLoadStartModule`'s code.
    WouldNotLoad { path: String, code: u32 },
}

/// What a program of `shader_programs` draws, as the player knows it.
pub fn effect(program: &str) -> &'static str {
    match program {
        "pool_v" | "pool_f" => "the headlight pool on the road",
        "drops_f" => "the rain on the lens",
        "bloom_bright_f" | "bloom_blur_f" | "bloom_final_f" => "Over Bright",
        "motion_blur_f" | "motion_mix_f" => "Motion Blur",
        "contrast_f" => "Enhanced Contrast",
        "depth_alpha_v" | "depth_alpha_f" | "dof_f" => "Depth of Field",
        "movie_f" => "the movies (they are skipped)",
        "cutout_f" => "the clean edges of trees and fences",
        "envmap_v" | "envmap_f" => "the car's reflection",
        "world_lit_v" | "world_lit_f" | "world_beam_v" | "world_beam_f" | "car_lit_v"
        | "car_lit_f" => "the quicker drawing of the city and the car",
        _ => "other effects",
    }
}

/// The effects `absent` programs leave out, each once, in the programs'
/// order.
pub fn effects(absent: &[&str]) -> Vec<&'static str> {
    let mut out = Vec::new();
    for program in absent {
        let effect = effect(program);
        if !out.contains(&effect) {
            out.push(effect);
        }
    }
    out
}

/// Whether the notice is shown: a program missing because the compiler
/// could not be had (`compiler` its load's result, `None` when none was
/// needed), at a start of the game's own (`fresh`, not one of its own
/// relaunches).
pub fn wanted(absent: usize, compiler: Option<i32>, fresh: bool) -> bool {
    fresh && absent > 0 && compiler.is_some_and(|result| result < 0)
}

/// `text`'s words in lines of at most `width` characters, each begun
/// with `indent`.
fn wrap(text: &str, width: usize, indent: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        if !line.is_empty() && line.len() + 1 + word.len() > width {
            lines.push(std::mem::take(&mut line));
        }
        if line.is_empty() {
            line.push_str(indent);
        } else {
            line.push(' ');
        }
        line.push_str(word);
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// The widest line the main menu's box holds at its size.
pub const WIDTH: usize = 78;

/// The notice's lines, the first its title (the save report's box draws
/// them, `main.rs`).
pub fn lines(why: &Why, absent: &[&str]) -> Vec<String> {
    let mut out = vec!["The shader compiler is missing".to_string(), String::new()];
    let have = match why {
        Why::Missing => format!(
            "Some of this game's graphics are built on the Vita by the system's shader \
             compiler, {}, which this Vita does not have.",
            COMPILER_PATHS[0]
        ),
        Why::WouldNotLoad { path, code } => format!(
            "Some of this game's graphics are built on the Vita by the system's shader \
             compiler. {path} is there but would not load (0x{code:08X}): it was not \
             written whole."
        ),
    };
    out.extend(wrap(&have, WIDTH, ""));
    out.push("Until it is there, these are left out or drawn plainer:".to_string());
    out.extend(wrap(&effects(absent).join(", "), WIDTH, "  "));
    out.push(String::new());
    let steps = format!(
        "To get it{}: install ShaRKBR33D \
         (https://github.com/Rinnegatamante/ShaRKBR33D/releases) and run it once on \
         Wi-Fi with internet; it works in stages and asks to be started again between \
         them, and ends by writing that file. Then start this game again: it builds \
         its graphics once and keeps them.",
        match why {
            Why::Missing => "",
            Why::WouldNotLoad { .. } => " again",
        }
    );
    out.extend(wrap(&steps, WIDTH, ""));
    out.push(String::new());
    out.push("X or CIRCLE closes this; the game goes on without them.".to_string());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shown_only_for_a_missing_compiler_at_a_fresh_start() {
        assert!(wanted(3, Some(-0x7FFE_FFFE), true));
        assert!(!wanted(3, Some(-0x7FFE_FFFE), false), "a relaunch");
        assert!(!wanted(0, Some(-0x7FFE_FFFE), true), "every program kept");
        assert!(!wanted(2, Some(0x4001_0003), true), "a compile that failed");
        assert!(!wanted(2, None, true), "no compiler asked for");
    }

    #[test]
    fn the_notice_names_the_file_the_effects_and_the_way() {
        let text = lines(
            &Why::Missing,
            &["pool_v", "pool_f", "bloom_bright_f", "movie_f"],
        );
        assert_eq!(text[0], "The shader compiler is missing");
        let all = text.join("\n");
        assert!(all.contains("ur0:data/libshacccg.suprx"));
        assert!(all.contains("the headlight pool on the road, Over Bright, the movies"));
        assert_eq!(all.matches("headlight pool").count(), 1, "each effect once");
        assert!(all.contains("ShaRKBR33D"));
        assert!(all.contains("https://github.com/Rinnegatamante/ShaRKBR33D/releases"));
        assert!(all.contains("Wi-Fi"));
        assert!(text.last().unwrap().starts_with("X or CIRCLE"));
        for line in &text {
            assert!(line.len() <= WIDTH, "{line}");
        }
        // Every program the runtime has, in the box at once.
        let every: Vec<&str> = [
            "pool_v",
            "pool_f",
            "drops_f",
            "bloom_bright_f",
            "bloom_blur_f",
            "car_lit_v",
            "car_lit_f",
            "bloom_final_f",
            "motion_blur_f",
            "motion_mix_f",
            "contrast_f",
            "movie_f",
            "cutout_f",
            "envmap_v",
            "envmap_f",
            "world_lit_v",
            "world_lit_f",
            "world_beam_v",
            "world_beam_f",
            "depth_alpha_v",
            "depth_alpha_f",
            "dof_f",
        ]
        .to_vec();
        assert!(effects(&every)
            .iter()
            .all(|effect| *effect != "other effects"));
        let all_lines = lines(&Why::Missing, &every);
        assert!(all_lines.len() <= 22, "{} lines", all_lines.len());
    }

    #[test]
    fn a_file_that_will_not_load_asks_for_it_again() {
        let text = lines(
            &Why::WouldNotLoad {
                path: COMPILER_PATHS[1].to_string(),
                code: 0x8002_D013,
            },
            &["dof_f"],
        )
        .join("\n");
        assert!(text.contains("ur0:data/external/libshacccg.suprx is there but would not load"));
        assert!(text.contains("0x8002D013"));
        assert!(text.contains("To get it again"));
        assert!(text.contains("Depth of Field"));
    }
}
