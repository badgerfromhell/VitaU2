//! The window: Disclaimer, Folders, Check, Saves, Run, Done.

use crate::check::{self, Report};
use crate::cook;
use crate::detect;
use crate::files::{self, gb};
use crate::job::{self, Options, Reporter, StepState, Stop, Summary};
use crate::manifest::Manifest;
use crate::notes;
use crate::saves::{self, Profile};
use eframe::egui::{self, Color32, RichText};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

const GREEN: Color32 = Color32::from_rgb(110, 200, 120);
const YELLOW: Color32 = Color32::from_rgb(230, 190, 90);
const RED: Color32 = Color32::from_rgb(235, 100, 90);

pub fn run() {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(concat!(env!("NFSU2_APP_NAME"), " Setup"))
            .with_inner_size([900.0, 640.0])
            .with_min_inner_size([720.0, 520.0]),
        centered: true,
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    let _ = eframe::run_native(
        concat!(env!("NFSU2_APP_NAME"), " Setup"),
        options,
        Box::new(|cc| {
            cc.egui_ctx.set_theme(egui::Theme::Dark);
            Ok(Box::new(App::new()))
        }),
    );
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Page {
    Disclaimer,
    Folders,
    Check,
    Saves,
    Run,
    Done,
}

const PAGES: [(Page, &str); 6] = [
    (Page::Disclaimer, "Disclaimer"),
    (Page::Folders, "Folders"),
    (Page::Check, "Check"),
    (Page::Saves, "Saves"),
    (Page::Run, "Run"),
    (Page::Done, "Done"),
];

/// A check running or done.
struct CheckJob {
    game: PathBuf,
    cancel: Arc<AtomicBool>,
    state: Arc<Mutex<CheckState>>,
}

#[derive(Default)]
struct CheckState {
    fraction: f32,
    current: String,
    result: Option<Result<Option<Report>, String>>,
}

/// A run going or ended.
struct RunJob {
    cancel: Arc<AtomicBool>,
    shared: Arc<Mutex<RunShared>>,
}

#[derive(Default)]
struct RunShared {
    titles: Vec<String>,
    states: Vec<StepState>,
    overall: f32,
    step: f32,
    text: String,
    log: Vec<String>,
    result: Option<Result<Summary, Stop>>,
}

struct GuiReporter {
    shared: Arc<Mutex<RunShared>>,
    ctx: egui::Context,
}

impl Reporter for GuiReporter {
    fn steps(&self, titles: &[String]) {
        let mut s = self.shared.lock().unwrap();
        s.titles = titles.to_vec();
        s.states = vec![StepState::Pending; titles.len()];
        self.ctx.request_repaint();
    }

    fn step(&self, index: usize, state: StepState) {
        if let Some(s) = self.shared.lock().unwrap().states.get_mut(index) {
            *s = state;
        }
        self.ctx.request_repaint();
    }

    fn progress(&self, overall: f32, step: f32, text: &str) {
        let mut s = self.shared.lock().unwrap();
        s.overall = overall;
        s.step = step;
        if !text.is_empty() {
            s.text = text.to_string();
        }
        self.ctx.request_repaint();
    }

    fn log(&self, line: &str) {
        let mut s = self.shared.lock().unwrap();
        s.log.push(line.to_string());
        if s.log.len() > 500 {
            s.log.drain(..100);
        }
        self.ctx.request_repaint();
    }
}

struct App {
    page: Page,
    understood: bool,
    game: String,
    game_from: String,
    out: String,
    out_edited: bool,
    include_game: bool,
    movies: bool,
    /// The game folder's known files' bytes, by folder.
    game_bytes: Option<(PathBuf, (u64, u64))>,
    sizing: Option<(PathBuf, Arc<Mutex<Option<(u64, u64)>>>)>,
    /// The output's free space and bytes already there, by folder.
    space: Option<(PathBuf, Option<u64>, u64)>,
    check: Option<CheckJob>,
    accept_untested: bool,
    saves_dir: String,
    profiles: Vec<(Profile, bool)>,
    saves_skipped: Vec<String>,
    saves_read: Option<PathBuf>,
    run: Option<RunJob>,
    close_when_stopped: bool,
}

impl App {
    fn new() -> App {
        let (game, from) = match detect::find_game() {
            Some((g, from)) => (g.display().to_string(), format!("found from the {from}")),
            None => (String::new(), String::new()),
        };
        let out = if game.is_empty() {
            String::new()
        } else {
            detect::default_output(Path::new(&game))
                .display()
                .to_string()
        };
        App {
            page: Page::Disclaimer,
            understood: false,
            game,
            game_from: from,
            out,
            out_edited: false,
            include_game: true,
            movies: job::has_ffmpeg(),
            game_bytes: None,
            sizing: None,
            space: None,
            check: None,
            accept_untested: false,
            saves_dir: detect::saves_folder()
                .map(|p| p.display().to_string())
                .unwrap_or_default(),
            profiles: Vec::new(),
            saves_skipped: Vec::new(),
            saves_read: None,
            run: None,
            close_when_stopped: false,
        }
    }

    fn game_path(&self) -> PathBuf {
        PathBuf::from(self.game.trim())
    }

    fn out_path(&self) -> PathBuf {
        PathBuf::from(self.out.trim())
    }

    fn saves_path(&self) -> Option<PathBuf> {
        let s = self.saves_dir.trim();
        (!s.is_empty()).then(|| PathBuf::from(s))
    }

    fn running(&self) -> bool {
        self.run
            .as_ref()
            .is_some_and(|r| r.shared.lock().unwrap().result.is_none())
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // Closing mid-run stops the run cleanly first.
        if ctx.input(|i| i.viewport().close_requested()) && self.running() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            if let Some(r) = &self.run {
                r.cancel.store(true, Ordering::Relaxed);
            }
            self.close_when_stopped = true;
        }
        if self.close_when_stopped && !self.running() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }

        egui::Panel::top("pages").show(ui, |ui| {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.heading(concat!(env!("NFSU2_APP_NAME"), " Setup"));
                ui.add_space(16.0);
                for (i, (page, name)) in PAGES.iter().enumerate() {
                    let text = format!("{} {name}", i + 1);
                    let rich = if *page == self.page {
                        RichText::new(text).strong().color(Color32::WHITE)
                    } else if *page < self.page {
                        RichText::new(text).color(Color32::GRAY)
                    } else {
                        RichText::new(text).weak()
                    };
                    ui.label(rich);
                    if i + 1 < PAGES.len() {
                        ui.label(RichText::new(">").weak());
                    }
                }
            });
            ui.add_space(6.0);
        });

        egui::Panel::bottom("buttons").show(ui, |ui| {
            ui.add_space(8.0);
            ui.horizontal(|ui| self.buttons(ui));
            ui.add_space(8.0);
        });

        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| match self.page {
                    Page::Disclaimer => self.disclaimer(ui),
                    Page::Folders => self.folders(ui),
                    Page::Check => self.check_page(ui),
                    Page::Saves => self.saves_page(ui),
                    Page::Run => self.run_page(ui),
                    Page::Done => self.done_page(ui),
                });
        });
    }
}

impl App {
    fn buttons(&mut self, ui: &mut egui::Ui) {
        let back = match self.page {
            Page::Folders => Some(Page::Disclaimer),
            Page::Check => Some(Page::Folders),
            Page::Saves => Some(Page::Check),
            Page::Run if !self.running() => Some(Page::Saves),
            _ => None,
        };
        if let Some(to) = back {
            if ui.button("  Back  ").clicked() {
                if self.page == Page::Check {
                    if let Some(c) = &self.check {
                        c.cancel.store(true, Ordering::Relaxed);
                    }
                }
                if self.page == Page::Run {
                    self.run = None;
                }
                self.page = to;
            }
        }
        ui.with_layout(
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| match self.page {
                Page::Disclaimer => {
                    if ui
                        .add_enabled(self.understood, egui::Button::new("  Next  "))
                        .clicked()
                    {
                        self.page = Page::Folders;
                    }
                }
                Page::Folders => {
                    let ok = self.folders_ok();
                    if ui.add_enabled(ok, egui::Button::new("  Next  ")).clicked() {
                        self.start_check(ui.ctx());
                        self.page = Page::Check;
                    }
                }
                Page::Check => {
                    let ok = self
                        .check_report()
                        .is_some_and(|r| r.usable() && (r.clean() || self.accept_untested));
                    if ui.add_enabled(ok, egui::Button::new("  Next  ")).clicked() {
                        self.read_saves(true);
                        self.page = Page::Saves;
                    }
                }
                Page::Saves => {
                    if ui.button("  Start  ").clicked() {
                        self.start_run(ui.ctx());
                        self.page = Page::Run;
                    }
                }
                Page::Run => {
                    let ended = self
                        .run
                        .as_ref()
                        .map(|r| r.shared.lock().unwrap().result.as_ref().map(|r| r.is_ok()));
                    match ended {
                        Some(None) => {
                            let stopping = self
                                .run
                                .as_ref()
                                .is_some_and(|r| r.cancel.load(Ordering::Relaxed));
                            let label = if stopping {
                                "  Stopping...  "
                            } else {
                                "  Cancel  "
                            };
                            if ui
                                .add_enabled(!stopping, egui::Button::new(label))
                                .clicked()
                            {
                                if let Some(r) = &self.run {
                                    r.cancel.store(true, Ordering::Relaxed);
                                }
                            }
                        }
                        Some(Some(true)) => {
                            if ui.button("  Next  ").clicked() {
                                self.page = Page::Done;
                            }
                        }
                        _ => {
                            if ui.button("  Run again  ").clicked() {
                                self.start_run(ui.ctx());
                            }
                        }
                    }
                }
                Page::Done => {
                    if ui.button("  Close  ").clicked() {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    if ui.button("  Open the folder  ").clicked() {
                        let _ = std::process::Command::new("explorer")
                            .arg(self.out_path())
                            .spawn();
                    }
                }
            },
        );
    }

    fn disclaimer(&mut self, ui: &mut egui::Ui) {
        ui.add_space(8.0);
        ui.heading("Before you start");
        ui.add_space(8.0);
        for para in notes::DISCLAIMER.split("\n\n") {
            for line in para.lines() {
                ui.label(RichText::new(line).size(15.0));
            }
            ui.add_space(6.0);
        }
        ui.add_space(12.0);
        ui.checkbox(
            &mut self.understood,
            RichText::new("I understand").size(15.0),
        );
    }

    fn folders_ok(&self) -> bool {
        let game = self.game_path();
        detect::validate(&game).is_ok()
            && detect::output_problem(&game, &self.out_path(), self.saves_path().as_deref())
                .is_none()
            && self.space_short() == Some(false)
    }

    /// The bytes needed and whether the drive has them; `None` while sizing.
    fn space_numbers(&self) -> Option<(u64, Option<u64>)> {
        let (game_bytes, movie_source) = self.game_bytes.as_ref()?.1;
        let (_, free, present) = self.space.as_ref()?;
        let needed = job::space_needed(
            game_bytes,
            movie_source,
            self.include_game,
            self.movies,
            *present,
        );
        Some((needed, *free))
    }

    fn space_short(&self) -> Option<bool> {
        self.space_numbers()
            .map(|(needed, free)| free.is_some_and(|f| f < needed))
    }

    /// Keeps the sizes current for the folders shown.
    fn refresh_sizes(&mut self, ctx: &egui::Context) {
        let game = self.game_path();
        if detect::validate(&game).is_ok() {
            let current = self.game_bytes.as_ref().is_some_and(|(p, _)| *p == game);
            if !current {
                let sized = match &self.sizing {
                    Some((p, slot)) if *p == game => Some(*slot.lock().unwrap()),
                    _ => None,
                };
                match sized {
                    Some(Some(bytes)) => {
                        self.game_bytes = Some((game.clone(), bytes));
                        self.sizing = None;
                    }
                    Some(None) => {}
                    None => {
                        let slot = Arc::new(Mutex::new(None));
                        let (g, s, c) = (game.clone(), slot.clone(), ctx.clone());
                        std::thread::spawn(move || {
                            *s.lock().unwrap() = Some(check::present_bytes(&g));
                            c.request_repaint();
                        });
                        self.sizing = Some((game, slot));
                    }
                }
            }
        }
        let out = self.out_path();
        if !self.space.as_ref().is_some_and(|(p, _, _)| *p == out) && out.is_absolute() {
            let present = if out.join(crate::manifest::FILE).is_file() {
                Manifest::load(&out).bytes_present()
            } else {
                0
            };
            self.space = Some((out.clone(), files::free_space(&out), present));
        }
    }

    fn folders(&mut self, ui: &mut egui::Ui) {
        self.refresh_sizes(ui.ctx());
        ui.add_space(8.0);
        ui.heading("The game folder");
        ui.label("The PC game's install folder, with GLOBAL, TRACKS and LANGUAGES in it. It is only read.");
        ui.horizontal(|ui| {
            let w = ui.available_width() - 90.0;
            if ui
                .add(egui::TextEdit::singleline(&mut self.game).desired_width(w))
                .changed()
            {
                self.game_from.clear();
                self.game_changed();
            }
            if ui.button("Browse...").clicked() {
                if let Some(dir) = rfd::FileDialog::new()
                    .set_title("The game folder")
                    .set_directory(self.game_path())
                    .pick_folder()
                {
                    self.game = dir.display().to_string();
                    self.game_from.clear();
                    self.game_changed();
                }
            }
        });
        let game = self.game_path();
        match detect::validate(&game) {
            Ok(()) if self.game.trim().is_empty() => {}
            Ok(()) => {
                let from = if self.game_from.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", self.game_from)
                };
                ui.colored_label(GREEN, format!("The game is here{from}."));
            }
            Err(_) if self.game.trim().is_empty() => {
                ui.colored_label(YELLOW, "The game was not found: choose its folder.");
            }
            Err(missing) => {
                ui.colored_label(
                    RED,
                    format!("Not the game's folder: no {}.", missing.join(", ")),
                );
            }
        }

        ui.add_space(16.0);
        ui.heading("The output folder");
        ui.label("Everything for the Vita is written here: the app, the files for the memory card, a README.");
        ui.horizontal(|ui| {
            let w = ui.available_width() - 90.0;
            if ui
                .add(egui::TextEdit::singleline(&mut self.out).desired_width(w))
                .changed()
            {
                self.out_edited = true;
            }
            if ui.button("Browse...").clicked() {
                let start = self.out_path();
                let start = start.parent().map(Path::to_path_buf).unwrap_or(start);
                if let Some(dir) = rfd::FileDialog::new()
                    .set_title("The output folder")
                    .set_directory(start)
                    .pick_folder()
                {
                    self.out = dir.display().to_string();
                    self.out_edited = true;
                }
            }
        });
        let out = self.out_path();
        match detect::output_problem(&game, &out, self.saves_path().as_deref()) {
            Some(p) => {
                ui.colored_label(RED, p);
            }
            None => {
                if let Some(note) = detect::output_note(&out) {
                    ui.colored_label(YELLOW, note);
                }
            }
        }

        ui.add_space(16.0);
        let size = self
            .game_bytes
            .as_ref()
            .filter(|(p, _)| *p == game)
            .map_or(String::new(), |(_, b)| format!(" ({})", gb(b.0)));
        ui.checkbox(
            &mut self.include_game,
            format!(
                "Include the game files{size}: untick only if the Vita has ux0:data/nfsu2/ already"
            ),
        );
        ui.add_enabled_ui(job::has_ffmpeg(), |ui| {
            ui.checkbox(
                &mut self.movies,
                "Re-encode the movies for the Vita's video decoder (ffmpeg, built in)",
            );
        });
        if !job::has_ffmpeg() {
            ui.label(
                RichText::new(
                    "This setup build carries no ffmpeg: the game will play the original movies.",
                )
                .weak(),
            );
        }

        ui.add_space(16.0);
        ui.heading("Space");
        match self.space_numbers() {
            None => {
                ui.label("Measuring...");
            }
            Some((needed, free)) => {
                ui.horizontal(|ui| {
                    ui.label(format!("Needed: {}", gb(needed)));
                    ui.add_space(24.0);
                    ui.label(format!(
                        "Free on the output drive: {}",
                        free.map_or("unknown".into(), gb)
                    ));
                });
                if free.is_some_and(|f| f < needed) {
                    ui.colored_label(
                        RED,
                        format!(
                            "Not enough free space: {} more is needed on the output drive.",
                            gb(needed - free.unwrap_or(0))
                        ),
                    );
                }
                ui.label(
                    RichText::new(format!(
                        "The game files, the world cook ({}), the movies, the app and a margin for temporary files.",
                        job::region_list()
                    ))
                    .weak(),
                );
            }
        }
    }

    fn game_changed(&mut self) {
        if !self.out_edited {
            let game = self.game_path();
            if detect::validate(&game).is_ok() {
                self.out = detect::default_output(&game).display().to_string();
            }
        }
    }

    fn start_check(&mut self, ctx: &egui::Context) {
        let game = self.game_path();
        if let Some(c) = &self.check {
            let done = c
                .state
                .lock()
                .unwrap()
                .result
                .as_ref()
                .is_some_and(|r| matches!(r, Ok(Some(_))));
            if c.game == game && done {
                return;
            }
            c.cancel.store(true, Ordering::Relaxed);
        }
        self.accept_untested = false;
        let cancel = Arc::new(AtomicBool::new(false));
        let state = Arc::new(Mutex::new(CheckState::default()));
        let (g, cn, st, c) = (game.clone(), cancel.clone(), state.clone(), ctx.clone());
        std::thread::spawn(move || {
            let result = check::run(&g, &cn, &mut |f, name| {
                let mut s = st.lock().unwrap();
                s.fraction = f;
                s.current = name.to_string();
                c.request_repaint();
            });
            st.lock().unwrap().result = Some(result);
            c.request_repaint();
        });
        self.check = Some(CheckJob {
            game,
            cancel,
            state,
        });
    }

    fn check_report(&self) -> Option<Report> {
        let c = self.check.as_ref()?;
        let s = c.state.lock().unwrap();
        match &s.result {
            Some(Ok(Some(r))) => Some(r.clone()),
            _ => None,
        }
    }

    fn check_page(&mut self, ui: &mut egui::Ui) {
        ui.add_space(8.0);
        ui.heading("Checking the game files");
        ui.label(format!(
            "Every file the port reads is compared with a clean install of the 1.2 patch ({} files).",
            crate::known_files::FILES.len()
        ));
        ui.add_space(8.0);
        let Some(c) = &self.check else {
            return;
        };
        let (fraction, current, result) = {
            let s = c.state.lock().unwrap();
            (s.fraction, s.current.clone(), s.result.clone())
        };
        match result {
            None => {
                ui.add(egui::ProgressBar::new(fraction).show_percentage());
                ui.label(RichText::new(current).weak());
            }
            Some(Err(e)) => {
                ui.colored_label(RED, format!("The check failed: {e}"));
            }
            Some(Ok(None)) => {
                ui.colored_label(YELLOW, "The check was stopped.");
            }
            Some(Ok(Some(r))) => {
                ui.add(egui::ProgressBar::new(1.0).show_percentage());
                ui.add_space(8.0);
                let colour = if !r.usable() {
                    RED
                } else if r.clean() {
                    GREEN
                } else {
                    YELLOW
                };
                let headline = if !r.usable() {
                    "The port cannot run from this folder."
                } else if r.clean() {
                    "All the files match the 1.2 install."
                } else {
                    "This install is modded or not the known 1.2 version."
                };
                ui.colored_label(colour, RichText::new(headline).strong().size(15.0));
                ui.add_space(6.0);
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    for line in r.lines() {
                        ui.label(RichText::new(line).monospace());
                    }
                });
                if r.usable() && !r.clean() {
                    ui.add_space(8.0);
                    ui.colored_label(
                        YELLOW,
                        "Modded installs and versions other than 1.2 are untested and may not work on the Vita. \
                         The files are copied as they are.",
                    );
                    ui.checkbox(&mut self.accept_untested, "Continue anyway");
                }
            }
        }
    }

    fn read_saves(&mut self, keep_ticks: bool) {
        let Some(dir) = self.saves_path() else {
            self.profiles.clear();
            self.saves_skipped.clear();
            self.saves_read = None;
            return;
        };
        if keep_ticks && self.saves_read.as_ref() == Some(&dir) {
            return;
        }
        let (found, skipped) = saves::find(&dir);
        self.profiles = found.into_iter().map(|p| (p, true)).collect();
        self.saves_skipped = skipped;
        self.saves_read = Some(dir);
    }

    fn saves_page(&mut self, ui: &mut egui::Ui) {
        ui.add_space(8.0);
        ui.heading("PC saves");
        ui.label(
            "Profiles ticked here are copied (never moved or changed) into the Vita's save folder, \
             where the game lists each as \"<name> (PC)\" beside its own.",
        );
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let w = ui.available_width() - 90.0;
            if ui
                .add(egui::TextEdit::singleline(&mut self.saves_dir).desired_width(w))
                .lost_focus()
            {
                self.read_saves(false);
            }
            if ui.button("Browse...").clicked() {
                let mut dialog = rfd::FileDialog::new().set_title("The PC game's save folder");
                if let Some(p) = self.saves_path() {
                    dialog = dialog.set_directory(p);
                }
                if let Some(dir) = dialog.pick_folder() {
                    self.saves_dir = dir.display().to_string();
                    self.read_saves(false);
                }
            }
        });
        ui.add_space(8.0);
        if self.profiles.is_empty() {
            ui.label("No PC profiles here. That is fine: the Vita starts its own.");
        } else {
            ui.horizontal(|ui| {
                if ui.small_button("All").clicked() {
                    self.profiles.iter_mut().for_each(|(_, t)| *t = true);
                }
                if ui.small_button("None").clicked() {
                    self.profiles.iter_mut().for_each(|(_, t)| *t = false);
                }
            });
            for (p, ticked) in &mut self.profiles {
                let saved = p
                    .modified
                    .map_or(String::new(), |t| format!(", saved {}", &job::utc(t)[..10]));
                ui.checkbox(
                    ticked,
                    format!(
                        "{}  ({} cover photo{}, {:.1} MB{saved})",
                        p.name,
                        p.covers(),
                        if p.covers() == 1 { "" } else { "s" },
                        p.bytes as f64 / 1_048_576.0
                    ),
                );
            }
        }
        for s in &self.saves_skipped {
            ui.colored_label(
                YELLOW,
                format!("{s}: the port reads profile names of letters and digits only (up to 15); not listed."),
            );
        }
        ui.add_space(16.0);
        ui.label(
            RichText::new(
                "Start writes into the output folder; it can be cancelled and run again later.",
            )
            .weak(),
        );
    }

    fn start_run(&mut self, ctx: &egui::Context) {
        let Some(report) = self.check_report() else {
            return;
        };
        let opts = Options {
            game: self.game_path(),
            out: self.out_path(),
            game_files: self.include_game,
            movies: self.movies,
            saves_dir: self.saves_path(),
            profiles: self
                .profiles
                .iter()
                .filter(|(_, t)| *t)
                .map(|(p, _)| p.clone())
                .collect(),
            stop_after_files: None,
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let shared = Arc::new(Mutex::new(RunShared::default()));
        let rep = GuiReporter {
            shared: shared.clone(),
            ctx: ctx.clone(),
        };
        let cn = cancel.clone();
        std::thread::spawn(move || {
            let driver = cook::driver();
            let result = job::run(&opts, &report, driver.as_ref(), &rep, &cn);
            rep.shared.lock().unwrap().result = Some(result);
            rep.ctx.request_repaint();
        });
        self.run = Some(RunJob { cancel, shared });
        // The space shown on Folders is stale now.
        self.space = None;
    }

    fn run_page(&mut self, ui: &mut egui::Ui) {
        ui.add_space(8.0);
        ui.heading("Preparing the files");
        ui.add_space(6.0);
        let Some(r) = &self.run else {
            return;
        };
        let s = r.shared.lock().unwrap();
        ui.add(egui::ProgressBar::new(s.overall).show_percentage());
        ui.add_space(6.0);
        for (title, state) in s.titles.iter().zip(&s.states) {
            ui.horizontal(|ui| {
                let (mark, colour, note) = match state {
                    StepState::Pending => ("waiting", Color32::GRAY, String::new()),
                    StepState::Running => ("working", Color32::WHITE, String::new()),
                    StepState::Done(n) => ("done", GREEN, n.clone()),
                    StepState::Skipped(n) => ("skipped", Color32::GRAY, n.clone()),
                    StepState::Failed(n) => ("failed", RED, n.clone()),
                };
                ui.add_sized(
                    [70.0, 18.0],
                    egui::Label::new(RichText::new(mark).color(colour)),
                );
                ui.label(RichText::new(title).strong());
                if !note.is_empty() {
                    ui.label(RichText::new(note).weak());
                }
            });
        }
        ui.add_space(6.0);
        if s.result.is_none() {
            ui.add(egui::ProgressBar::new(s.step));
            ui.label(RichText::new(&s.text).weak());
        }
        match &s.result {
            Some(Err(Stop::Cancelled)) => {
                ui.colored_label(
                    YELLOW,
                    "Cancelled. What was finished is kept: Run again resumes from there.",
                );
            }
            Some(Err(Stop::Failed(e))) => {
                ui.colored_label(RED, format!("Failed: {e}"));
                ui.label("The log is setup-log.txt in the output folder. Run again resumes from where it stopped.");
            }
            Some(Ok(_)) => {
                ui.colored_label(GREEN, "Finished.");
            }
            None => {}
        }
        ui.add_space(8.0);
        egui::CollapsingHeader::new("Log")
            .default_open(false)
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .max_height(220.0)
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        for line in &s.log {
                            ui.label(RichText::new(line).monospace().size(11.0));
                        }
                    });
            });
    }

    fn done_page(&mut self, ui: &mut egui::Ui) {
        ui.add_space(8.0);
        ui.heading("Done");
        let Some(r) = &self.run else {
            return;
        };
        let s = r.shared.lock().unwrap();
        let Some(Ok(summary)) = &s.result else {
            return;
        };
        for line in &summary.lines {
            ui.label(line);
        }
        ui.add_space(10.0);
        ui.label(RichText::new("On the Vita, in short").strong());
        for line in [
            "1. HENkaku Enso with Enable Unsafe Homebrew, VitaShell, and ShaRKBR33D run once (the shader compiler).",
            "2. VitaShell's USB mode (Memory Card): copy the CONTENTS of the output's ux0 folder onto the card's root.",
            concat!("3. Copy ", env!("NFSU2_APP_FILE"), ".vpk to ux0:downloads/, eject the drive in Windows, then install the .vpk in VitaShell."),
            "4. Start the game from the home screen.",
        ] {
            ui.label(line);
        }
        ui.add_space(10.0);
        ui.label(RichText::new("README.txt").strong());
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            egui::ScrollArea::vertical()
                .id_salt("readme")
                .max_height(320.0)
                .show(ui, |ui| {
                    ui.label(RichText::new(&summary.readme).monospace().size(12.0));
                });
        });
    }
}
