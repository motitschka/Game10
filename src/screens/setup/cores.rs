//! First-run Setup step 4, "Download the Cores", one row per ticked Embedded System with its Core's download
//! state, and a note when a ticked System's Core needs a BIOS. Entering the step queues every
//! missing Core at once in a [`CoreQueue`], one download at a time; leaving it drops the queue,
//! which cancels the running download, and coming back queues what is still missing.

use std::path::Path;

use super::{Button, CONTENT_Y, Go, Model, Step, draw_state};
use crate::cores::{self, BiosRule, CoreInfo};
use crate::ctx::Ctx;
use crate::screens::core_queue::{CoreQueue, Job, percent};
use crate::screens::home::tilde;
use crate::systems::System;
use crate::ui::bay::{Palette, words};
use crate::ui::cover::ellipsize;
use crate::ui::desk;
use crate::ui::gfx::{Align, Gfx};
use crate::ui::input::{Action, Input, Pointer};
use crate::ui::lcd::{Icon, Lcd};
use crate::ui::nav::Hint;
use crate::ui::text::Weight;
use crate::ui::{Rect, hit};

/// The rows, in two columns.
const COLS: usize = 2;
const ROW_H: f32 = 68.0;
const PITCH: f32 = 77.0;
const COL_GAP: f32 = 16.0;
/// From one of the BIOS note's lines to the next.
const NOTE_LINE: f32 = 30.0;

/// One ticked Embedded System's row.
struct Row {
    system: &'static System,
    /// Its Core's index in the queue: Systems that share a Core share its state.
    core: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Focus {
    Row(usize),
    Button(Button),
}

pub struct Cores {
    rows: Vec<Row>,
    /// Each ticked Embedded System's Core once, built afresh on entering the step.
    queue: CoreQueue,
    /// Nothing while downloads run and none has failed.
    focus: Option<Focus>,
    /// Where the failed rows were drawn, for the mouse.
    hits: Vec<(Rect, usize)>,
}

impl Cores {
    pub fn new() -> Cores {
        Cores {
            rows: Vec::new(),
            queue: CoreQueue::new(Vec::new()),
            focus: None,
            hits: Vec::new(),
        }
    }

    fn failed(&self, row: usize) -> bool {
        self.queue.job(self.rows[row].core) == Job::Failed
    }

    fn failed_rows(&self) -> Vec<usize> {
        (0..self.rows.len()).filter(|&r| self.failed(r)).collect()
    }

    /// Keeps the focus on something that can take it: a failed row, or a button once something
    /// failed or nothing runs. While downloads run and none has failed, nothing has it.
    fn settle(&mut self) {
        let failed = self.failed_rows();
        self.focus = match self.focus {
            Some(Focus::Row(r)) if failed.contains(&r) => Some(Focus::Row(r)),
            Some(Focus::Button(b)) if !failed.is_empty() || !self.queue.running() => Some(Focus::Button(b)),
            _ => match failed.first() {
                Some(&r) => Some(Focus::Row(r)),
                None if self.queue.running() => None,
                None => Some(Focus::Button(Button::Continue)),
            },
        };
    }

    fn move_focus(&mut self, action: Action) {
        let failed = self.failed_rows();
        let at = |r| failed.iter().position(|&f| f == r).unwrap_or(0);
        self.focus = match (self.focus, action) {
            (Some(Focus::Row(r)), Action::Up) if at(r) > 0 => Some(Focus::Row(failed[at(r) - 1])),
            (Some(Focus::Row(r)), Action::Down) => match failed.get(at(r) + 1) {
                Some(&next) => Some(Focus::Row(next)),
                None => Some(Focus::Button(Button::Continue)),
            },
            (Some(Focus::Button(_)), Action::Up) => failed.last().map(|&r| Focus::Row(r)).or(self.focus),
            (Some(Focus::Button(Button::Back)), Action::Right) => Some(Focus::Button(Button::Continue)),
            (Some(Focus::Button(Button::Continue)), Action::Left) => Some(Focus::Button(Button::Back)),
            (focus, _) => focus,
        };
    }

    /// Queues the failed Core on `row` again.
    fn retry(&mut self, row: usize, ctx: &Ctx) {
        self.queue.enqueue(self.rows[row].core);
        self.queue.advance(ctx);
        self.settle();
    }

    fn confirm(&mut self, ctx: &Ctx) -> Go {
        match self.focus {
            Some(Focus::Row(r)) => self.retry(r, ctx),
            Some(Focus::Button(Button::Back)) => return Go::Back,
            Some(Focus::Button(Button::Continue)) => return Go::Next,
            None => {}
        }
        Go::Stay
    }

    /// How many rows each column holds.
    fn per_col(&self) -> usize {
        self.rows.len().div_ceil(COLS)
    }

    /// Row `i`'s rectangle, down the columns.
    fn rect(&self, i: usize) -> Rect {
        let per_col = self.per_col().max(1);
        let (col, row) = (i / per_col, i % per_col);
        let w = (desk::WIDTH - (COLS - 1) as f32 * COL_GAP) / COLS as f32;
        Rect::new(
            desk::LEFT + col as f32 * (w + COL_GAP),
            CONTENT_Y + row as f32 * PITCH,
            w,
            ROW_H,
        )
    }

    /// Where the BIOS note is under the rows, with `lines` lines.
    fn note_rect(&self, lines: usize) -> Rect {
        let y = CONTENT_Y + self.per_col() as f32 * PITCH + 14.0;
        Rect::new(desk::LEFT, y, desk::WIDTH, lines as f32 * NOTE_LINE)
    }

    fn draw_row(&self, gfx: &mut Gfx<'_>, look: Palette, i: usize, installed: bool) {
        let (row, r) = (&self.rows[i], self.rect(i));
        let job = self.queue.job(row.core);
        let core = sub_line(self.core_of(i));
        let names = (row.system.colour, row.system.name, core.as_str());
        let state = (&*state(job, installed), job == Job::Failed);
        draw_state(gfx, r, look, self.focus == Some(Focus::Row(i)), names, state);
        match job {
            Job::Done => desk::done(gfx, r, 1.0),
            Job::Running(f) => desk::done(gfx, r, f.unwrap_or(0.0)),
            _ => {}
        }
    }

    fn core_of(&self, i: usize) -> &'static CoreInfo {
        cores::for_system(self.rows[i].system).expect("a row's System has a downloaded Core")
    }

    /// The BIOS note under the rows: a line for each ticked System whose Core needs a BIOS.
    fn draw_note(&self, gfx: &mut Gfx<'_>, model: &Model, look: Palette) {
        let lines = bios_note(model);
        let r = self.note_rect(lines.len());
        let style = words(22, Weight::SemiBold, look.ink);
        for (k, line) in lines.iter().enumerate() {
            let text = ellipsize(line, r.w, |s| gfx.measure(s, style));
            let base = gfx.baseline(r.y + k as f32 * NOTE_LINE, NOTE_LINE, style);
            gfx.text(r.x, base, &text, style, Align::Left);
        }
    }

    /// How far all of it is, from 0 to 1.
    fn progress(&self) -> f32 {
        let part = |row: &Row| match self.queue.job(row.core) {
            Job::Running(f) => f.unwrap_or(0.0),
            Job::Waiting => 0.0,
            _ => 1.0,
        };
        self.rows.iter().map(part).sum::<f32>() / self.rows.len().max(1) as f32
    }
}

/// A row's sub-line: its Core, and PPSSPP's assets for PSP.
fn sub_line(core: &CoreInfo) -> String {
    if core.assets.is_some() {
        format!("{} and its assets", core.name)
    } else {
        core.name.to_owned()
    }
}

/// A row's state as the step words it: a running download shows only its percentage.
fn state(job: Job, installed: bool) -> String {
    match job {
        Job::Idle if installed => "Installed".to_owned(),
        Job::Idle => "Not downloaded".to_owned(),
        Job::Waiting => "Waiting".to_owned(),
        Job::Running(Some(f)) => format!("{}%", percent(f)),
        Job::Running(None) => "Downloading".to_owned(),
        Job::Failed => "Failed, retry".to_owned(),
        Job::Done => "Downloaded".to_owned(),
    }
}

/// What the BIOS note says: a line for each ticked System whose Core needs a BIOS, in System Order,
/// once for each BIOS. Empty when none does.
fn bios_note(model: &Model) -> Vec<String> {
    let mut rules: Vec<&BiosRule> = Vec::new();
    let mut lines = Vec::new();
    for system in model.ticked() {
        if let Some(rule) = cores::for_system(system).and_then(|core| core.bios)
            && !rules.contains(&rule)
        {
            rules.push(rule);
            lines.push(note_text(system, rule, &model.games_root));
        }
    }
    lines
}

/// The BIOS note for `system`, whose Core needs `rule`'s BIOS: what to put where, in its words.
fn note_text(system: &System, rule: &BiosRule, games_root: &Path) -> String {
    let dir = tilde(&rule.dir(games_root), dirs::home_dir().as_deref());
    format!(
        "{} needs a BIOS file: put {} in {dir}/.",
        system.name, rule.wording.ask_for
    )
}

impl Step for Cores {
    fn title(&self) -> &'static str {
        "Download the Cores"
    }

    fn explanation(&self) -> &'static str {
        "A Core is the part that plays a System inside Panthalassa. They come from the libretro buildbot, \
         Switch's from Panthalassa's own releases."
    }

    fn applies(&self, model: &Model) -> bool {
        model.ticked().any(|s| cores::for_system(s).is_some())
    }

    fn enter(&mut self, model: &Model, ctx: &mut Ctx) {
        let mut queued: Vec<&'static CoreInfo> = Vec::new();
        self.rows.clear();
        for system in model.ticked() {
            let Some(core) = cores::for_system(system) else {
                continue;
            };
            let at = match queued.iter().position(|&c| c == core) {
                Some(at) => at,
                None => {
                    queued.push(core);
                    queued.len() - 1
                }
            };
            self.rows.push(Row { system, core: at });
        }
        self.queue = CoreQueue::new(queued);
        let installed = self.queue.installed(&ctx.data_dir).to_vec();
        for (i, installed) in installed.into_iter().enumerate() {
            if !installed {
                self.queue.enqueue(i);
            }
        }
        self.queue.advance(ctx);
        self.focus = None;
        self.settle();
    }

    fn tick(&mut self, _: &Model, ctx: &mut Ctx) {
        self.queue.tick(ctx);
        self.settle();
    }

    fn leave(&mut self) {
        self.queue = CoreQueue::new(Vec::new());
        self.rows.clear();
        self.hits.clear();
    }

    fn can_continue(&self, _: &Model) -> bool {
        !self.queue.running()
    }

    fn busy(&self) -> bool {
        self.queue.running()
    }

    fn handle(&mut self, input: Input, _: &mut Model, ctx: &mut Ctx) -> Go {
        match input {
            Input::Action(Action::Confirm) => return self.confirm(ctx),
            Input::Action(action) if action.is_direction() => self.move_focus(action),
            Input::Pointer(Pointer::Move { x, y }) => {
                if let Some(r) = hit(&self.hits, x, y) {
                    self.focus = Some(Focus::Row(r));
                }
            }
            Input::Pointer(Pointer::Click { x, y }) => {
                if let Some(r) = hit(&self.hits, x, y) {
                    self.focus = Some(Focus::Row(r));
                    self.retry(r, ctx);
                }
            }
            _ => {}
        }
        Go::Stay
    }

    fn draw(&mut self, gfx: &mut Gfx<'_>, model: &Model, ctx: &Ctx, look: Palette) {
        let installed = self.queue.installed(&ctx.data_dir).to_vec();
        self.hits.clear();
        for i in 0..self.rows.len() {
            self.draw_row(gfx, look, i, installed[self.rows[i].core]);
            if self.failed(i) {
                self.hits.push((self.rect(i), i));
            }
        }
        self.draw_note(gfx, model, look);
    }

    fn lcd(&self, _: &Model, _: &Ctx) -> Lcd {
        if self.queue.running() {
            Lcd::Load(percent(self.progress()) as u8, "Cores".to_owned())
        } else if self.failed_rows().is_empty() {
            Lcd::icon(Icon::Tick, "All there", "")
        } else {
            Lcd::icon(Icon::Chip, "Download failed", "")
        }
    }

    fn watched(&self) -> Option<(f32, f32)> {
        let r = match self.focus {
            Some(Focus::Row(i)) => self.rect(i),
            Some(Focus::Button(_)) => return None,
            None => {
                let on_its_way = |row: &Row| matches!(self.queue.job(row.core), Job::Running(_));
                self.rect(self.rows.iter().position(on_its_way)?)
            }
        };
        Some((r.x + r.w / 2.0, r.y + r.h / 2.0))
    }

    fn hints(&self, _: &Model) -> Vec<Hint> {
        match self.focus {
            Some(Focus::Row(_)) => vec![Hint::new(&[Action::Confirm], "Retry")],
            _ => Vec::new(),
        }
    }

    fn focused_button(&self) -> Option<Button> {
        match self.focus {
            Some(Focus::Button(b)) => Some(b),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::Setup;
    use super::super::tests::act;
    use super::*;
    use crate::cores::testing::manual;
    use crate::cores::{DownloadState, MESEN};
    use crate::systems::SYSTEMS;
    use crate::ui::input::{InputKind, glyph_label};
    use crate::ui::nav::Screen;
    use std::cell::RefCell;
    use std::fs;
    use std::path::Path;
    use std::rc::Rc;
    use std::sync::{Arc, Mutex};

    /// Every download started, in order: a Core's name, or "PPSSPP assets", with the state the
    /// test sets to move it on.
    type Started = Rc<RefCell<Vec<(String, Arc<Mutex<DownloadState>>)>>>;

    /// A Ctx on a temporary data dir whose downloads never run on their own.
    fn world() -> (tempfile::TempDir, Ctx, Started) {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = Ctx::empty();
        ctx.data_dir = dir.path().join("data");
        let started: Started = Rc::default();
        let log = Rc::clone(&started);
        ctx.start_download = Box::new(move |core, _| {
            let (download, state) = manual();
            log.borrow_mut().push((core.name.to_owned(), state));
            download
        });
        let log = Rc::clone(&started);
        ctx.start_assets_download = Box::new(move |_, _| {
            let (download, state) = manual();
            log.borrow_mut().push(("PPSSPP assets".to_owned(), state));
            download
        });
        (dir, ctx, started)
    }

    /// Writes a dummy Core file where `is_installed` looks.
    fn install(ctx: &Ctx, core: &CoreInfo) {
        let path = cores::installed_path(&ctx.data_dir, core);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"dummy").unwrap();
    }

    fn names(started: &Started) -> Vec<String> {
        started.borrow().iter().map(|(name, _)| name.clone()).collect()
    }

    /// Moves the `n`th download started to `state`.
    fn set(started: &Started, n: usize, state: DownloadState) {
        *started.borrow()[n].1.lock().unwrap() = state;
    }

    fn model(root: &Path, ids: &[&str]) -> Model {
        let mut model = Model::new(root.join("Games"));
        for (i, system) in SYSTEMS.iter().enumerate() {
            model.ticked[i] = ids.contains(&system.id);
        }
        model
    }

    /// The step entered with `ids` ticked.
    fn entered(root: &Path, ids: &[&str], ctx: &mut Ctx) -> (Cores, Model) {
        let model = model(root, ids);
        let mut step = Cores::new();
        step.enter(&model, ctx);
        (step, model)
    }

    /// Each row's state, as drawn.
    fn states(step: &mut Cores, ctx: &Ctx) -> Vec<String> {
        let installed = step.queue.installed(&ctx.data_dir).to_vec();
        let rows = step.rows.iter();
        rows.map(|r| state(step.queue.job(r.core), installed[r.core]))
            .collect()
    }

    /// Setup on the Cores step with `ids`, all Embedded, ticked and their folders made.
    fn on_cores(root: &Path, ids: &[&str], ctx: &mut Ctx) -> Setup {
        let mut setup = Setup::new(root.join("Games"));
        setup.model = model(root, ids);
        act(&mut setup, ctx, Action::Settings);
        act(&mut setup, ctx, Action::Confirm);
        act(&mut setup, ctx, Action::Settings);
        assert_eq!(setup.step(), 4);
        setup
    }

    fn hints(setup: &Setup) -> Vec<&'static str> {
        setup.hints().iter().map(|h| h.text).collect()
    }

    #[test]
    fn the_step_is_passed_over_without_an_embedded_system() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!Cores::new().applies(&model(dir.path(), &["wiiu", "ps3"])));
        assert!(Cores::new().applies(&model(dir.path(), &["wiiu", "nes"])));
        assert!(
            Cores::new().applies(&model(dir.path(), &["wiiu", "switch"])),
            "Switch's swigino"
        );

        let mut setup = Setup::new(dir.path().join("Games"));
        setup.model = model(dir.path(), &["wiiu"]);
        setup.at = 2;
        assert_eq!(setup.neighbour(true), Some(4), "from step 3 on to step 5");
    }

    #[test]
    fn entering_queues_only_the_missing_cores_each_once_one_at_a_time() {
        let (dir, mut ctx, started) = world();
        install(&ctx, &MESEN);
        let (mut step, model) = entered(dir.path(), &["gba", "gbc", "nes", "gb", "wiiu"], &mut ctx);
        let systems: Vec<_> = step.rows.iter().map(|r| r.system.name).collect();
        assert_eq!(
            systems,
            ["NES", "Game Boy", "Game Boy Color", "Game Boy Advance"],
            "the ticked Embedded Systems in System Order"
        );
        let subs: Vec<_> = (0..step.rows.len()).map(|i| sub_line(step.core_of(i))).collect();
        assert_eq!(subs, ["Mesen", "SameBoy", "SameBoy", "mGBA"]);
        assert_eq!(names(&started), ["SameBoy"], "one at a time");
        assert_eq!(
            states(&mut step, &ctx),
            ["Installed", "Downloading", "Downloading", "Waiting"],
            "Game Boy and Game Boy Color share SameBoy"
        );

        set(
            &started,
            0,
            DownloadState::Running {
                received: 45,
                total: Some(100),
            },
        );
        step.tick(&model, &mut ctx);
        assert_eq!(states(&mut step, &ctx)[1..3], ["45%", "45%"]);
        set(&started, 0, DownloadState::Done(ctx.data_dir.clone()));
        step.tick(&model, &mut ctx);
        assert_eq!(
            names(&started),
            ["SameBoy", "mGBA"],
            "SameBoy once, then the next"
        );
        assert_eq!(
            states(&mut step, &ctx),
            ["Installed", "Downloaded", "Downloaded", "Downloading"]
        );
    }

    #[test]
    fn ppsspp_downloads_its_assets_then_its_core() {
        let (dir, mut ctx, started) = world();
        let (mut step, model) = entered(dir.path(), &["psp"], &mut ctx);
        assert_eq!(sub_line(step.core_of(0)), "PPSSPP and its assets");
        assert_eq!(names(&started), ["PPSSPP assets"]);
        set(&started, 0, DownloadState::Done(ctx.data_dir.clone()));
        step.tick(&model, &mut ctx);
        assert_eq!(names(&started), ["PPSSPP assets", "PPSSPP"]);
        assert_eq!(states(&mut step, &ctx), ["50%"]);
        assert!(!step.can_continue(&model));
        set(&started, 1, DownloadState::Done(ctx.data_dir.clone()));
        step.tick(&model, &mut ctx);
        assert_eq!(states(&mut step, &ctx), ["Downloaded"]);
        assert!(step.can_continue(&model));
    }

    #[test]
    fn continue_waits_for_the_downloads_and_a_failure_offers_a_retry_or_continue() {
        let (dir, mut ctx, started) = world();
        let ctx = &mut ctx;
        let mut setup = on_cores(dir.path(), &["nes"], ctx);
        assert_eq!(hints(&setup), ["Back"]);
        assert_eq!(setup.steps[setup.at].focused_button(), None, "nothing is focused");
        act(&mut setup, ctx, Action::Settings);
        act(&mut setup, ctx, Action::Down);
        act(&mut setup, ctx, Action::Confirm);
        assert_eq!(setup.step(), 4, "neither + nor A go on while downloading");

        set(&started, 0, DownloadState::Failed("no network".to_owned()));
        setup.tick(ctx);
        assert_eq!(hints(&setup), ["Retry", "Continue", "Back"]);
        act(&mut setup, ctx, Action::Confirm);
        assert_eq!(names(&started), ["Mesen", "Mesen"], "A on the failed row retries");
        assert_eq!(hints(&setup), ["Back"]);

        set(&started, 1, DownloadState::Failed("no network".to_owned()));
        setup.tick(ctx);
        act(&mut setup, ctx, Action::Down);
        assert_eq!(setup.steps[setup.at].focused_button(), Some(Button::Continue));
        assert_eq!(hints(&setup), ["Continue", "Back"]);
        act(&mut setup, ctx, Action::Confirm);
        assert_eq!(setup.step(), 5, "Continue goes on though the Core failed");
    }

    #[test]
    fn a_finished_step_focuses_continue() {
        let (dir, mut ctx, started) = world();
        let ctx = &mut ctx;
        let mut setup = on_cores(dir.path(), &["nes"], ctx);
        set(&started, 0, DownloadState::Done(ctx.data_dir.clone()));
        setup.tick(ctx);
        assert_eq!(setup.steps[setup.at].focused_button(), Some(Button::Continue));
        assert_eq!(hints(&setup), ["Continue", "Back"]);
    }

    #[test]
    fn setup_is_busy_while_a_core_downloads() {
        let (dir, mut ctx, started) = world();
        let ctx = &mut ctx;
        let mut setup = on_cores(dir.path(), &["nes"], ctx);
        assert!(setup.busy(), "Mesen is downloading");
        set(&started, 0, DownloadState::Done(ctx.data_dir.clone()));
        setup.tick(ctx);
        assert!(!setup.busy());
    }

    #[test]
    fn on_the_keyboard_the_focused_continue_hints_enter_not_ctrl_comma() {
        let (dir, mut ctx, started) = world();
        let ctx = &mut ctx;
        let mut setup = on_cores(dir.path(), &["nes"], ctx);
        set(&started, 0, DownloadState::Done(ctx.data_dir.clone()));
        ctx.input_kind = InputKind::Keyboard;
        setup.tick(ctx);
        assert_eq!(
            setup.hints(),
            [
                Hint::new(&[Action::Confirm], "Continue"),
                Hint::new(&[Action::Back], "Back")
            ]
        );
        let style = ctx.button_style;
        assert_eq!(glyph_label(Action::Confirm, InputKind::Keyboard, style), "Enter");
        act(&mut setup, ctx, Action::Confirm);
        assert_eq!(setup.step(), 5, "Enter on the focused Continue goes on");
    }

    #[test]
    fn leaving_cancels_the_download_and_coming_back_queues_it_again() {
        let (dir, mut ctx, started) = world();
        let ctx = &mut ctx;
        let mut setup = on_cores(dir.path(), &["nes", "snes"], ctx);
        assert_eq!(names(&started), ["Mesen"]);
        act(&mut setup, ctx, Action::Back);
        assert_eq!(setup.step(), 3);
        assert_eq!(
            Arc::strong_count(&started.borrow()[0].1),
            1,
            "the running Download was dropped"
        );

        install(ctx, &MESEN);
        act(&mut setup, ctx, Action::Settings);
        assert_eq!(setup.step(), 4);
        assert_eq!(names(&started), ["Mesen", "bsnes"], "only what is still missing");
    }

    #[test]
    fn the_bios_note_has_a_line_for_each_ticked_system_that_needs_a_bios() {
        let dir = tempfile::tempdir().unwrap();
        assert!(bios_note(&model(dir.path(), &["nes", "psp"])).is_empty());
        let bios = tilde(&dir.path().join("Games/bios"), dirs::home_dir().as_deref());
        let ps1 = format!(
            "PlayStation needs a BIOS file: put scph5500.bin, scph5501.bin or scph5502.bin in {bios}/."
        );
        let ps2 = format!(
            "PlayStation 2 needs a BIOS file: put your own BIOS dump, any file name, in {bios}/pcsx2/bios/."
        );
        assert_eq!(
            bios_note(&model(dir.path(), &["nes", "ps1"])),
            std::slice::from_ref(&ps1)
        );
        assert_eq!(
            bios_note(&model(dir.path(), &["ps2", "psp"])),
            std::slice::from_ref(&ps2)
        );
        assert_eq!(
            bios_note(&model(dir.path(), &["nes", "ps1", "ps2", "psp"])),
            [ps1, ps2],
            "PS1 and PS2 together, in System Order"
        );
    }

    /// With every System ticked, the BIOS note was hidden behind the hint bar.
    #[test]
    fn the_rows_and_the_bios_note_stay_above_the_buttons_with_every_system_ticked() {
        let (dir, mut ctx, _) = world();
        let all: Vec<&str> = SYSTEMS.iter().map(|s| s.id).collect();
        for n in 1..=all.len() {
            let (step, model) = entered(dir.path(), &all[..n], &mut ctx);
            let bottom = |r: Rect| r.y + r.h;
            for i in 0..step.rows.len() {
                let r = step.rect(i);
                assert!(
                    bottom(r) < super::super::buttons_y() && r.x + r.w <= desk::LEFT + desk::WIDTH,
                    "{n}: {i}"
                );
            }
            let note = step.note_rect(bios_note(&model).len());
            assert!(bottom(note) < super::super::buttons_y(), "{n}: {note:?}");
        }
    }

    #[test]
    fn the_ps2_bios_note_names_its_sub_folder() {
        let ps2 = crate::systems::by_id("ps2").unwrap();
        assert_eq!(
            note_text(ps2, &cores::PS2_BIOS, Path::new("/srv/Games")),
            "PlayStation 2 needs a BIOS file: put your own BIOS dump, any file name, in \
             /srv/Games/bios/pcsx2/bios/."
        );
    }
}
