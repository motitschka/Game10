//! First-run Setup (FR-CFG-4, US-36), shown when there is no Config: one screen that walks through
//! its steps beside the shark, five marks saying how far it is, after `setup` in
//! `design/panthalassa/32-checker-bay-screens.js`.
//!
//! What the player chose lives in one [`Model`] that every step reads and changes, so it survives
//! going Back and forward. Each step keeps its own focus. A step that doesn't apply to what is
//! ticked is passed over both ways, and Back from the first step quits Panthalassa. Finish, on the last
//! step, writes the Config and leaves it in `Ctx::setup_finished` for `app.rs` to switch to Home;
//! nothing before it writes the Config, so quitting earlier brings Setup back next time.

mod cores;
mod emulators;
mod folders;
mod key;
mod systems;

use std::path::{Path, PathBuf};

use crate::config::{self, Config, ConfigError};
use crate::ctx::Ctx;
use crate::library::db::{DbError, Library};
use crate::screens::behind::{self, Shown};
use crate::systems::{SYSTEMS, System};
use crate::ui::Rect;
use crate::ui::bay::{self, Palette, words};
use crate::ui::cover::ellipsize;
use crate::ui::desk::{self, BUTTON_GAP, BUTTON_H};
use crate::ui::gfx::{Align, Gfx};
use crate::ui::hit;
use crate::ui::input::{Action, Input, InputKind, Pointer};
use crate::ui::lcd::Lcd;
use crate::ui::nav::{Hint, Screen, Transition};
use crate::ui::text::Weight;
use crate::ui::theme::Colour;

/// Top of each step's content, below the title and two lines of explanation.
const CONTENT_Y: f32 = desk::TOP + 168.0;

/// Top of the buttons at the bottom.
fn buttons_y() -> f32 {
    desk::bottom() - BUTTON_H
}

/// What the player has chosen so far.
pub struct Model {
    /// Whether each System, by its index in `SYSTEMS`, is ticked.
    ticked: Vec<bool>,
    games_root: PathBuf,
    /// The folders "Create folders" made or found already there, under this Games Root.
    made: Vec<PathBuf>,
}

impl Model {
    fn new(games_root: PathBuf) -> Model {
        Model {
            ticked: vec![false; SYSTEMS.len()],
            games_root,
            made: Vec::new(),
        }
    }

    /// The ticked Systems, in System Order.
    pub fn ticked(&self) -> impl Iterator<Item = &'static System> + '_ {
        SYSTEMS
            .iter()
            .zip(&self.ticked)
            .filter(|&(_, &on)| on)
            .map(|(s, _)| s)
    }
}

/// The two buttons at the bottom of every step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Button {
    Back,
    Continue,
}

/// Where a step's input leads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Go {
    Stay,
    Back,
    Next,
}

/// One step: its own focus, input and drawing, over the shared [`Model`]. The header, title,
/// explanation and the Back and Continue buttons are drawn around it.
trait Step {
    fn title(&self) -> &'static str;
    fn explanation(&self) -> &'static str;
    /// Whether the step is shown for what is ticked.
    fn applies(&self, _model: &Model) -> bool {
        true
    }
    /// Called each time the step is shown.
    fn enter(&mut self, _model: &Model, _ctx: &mut Ctx) {}
    /// Called each frame while the step is shown.
    fn tick(&mut self, _model: &Model, _ctx: &mut Ctx) {}
    /// Called each time the step is left, forward or back, before the next one is entered: a step
    /// cancels its downloads, or clears something sensitive such as the typed SteamGridDB key.
    fn leave(&mut self) {}
    fn can_continue(&self, model: &Model) -> bool;
    /// Handles input other than Back and Continue (+, or Enter in a field typed into in place),
    /// which the frame handles. Confirm on a focused [`Button`] returns its [`Go`].
    fn handle(&mut self, input: Input, model: &mut Model, ctx: &mut Ctx) -> Go;
    /// Draws what is between the explanation and the buttons, from [`CONTENT_Y`] down.
    fn draw(&mut self, gfx: &mut Gfx<'_>, model: &Model, ctx: &Ctx, look: Palette);
    /// Draws the whole picture while a text field is open ([`Step::text_input`]).
    fn draw_entry(&mut self, _gfx: &mut Gfx<'_>, _ctx: &Ctx) {}
    /// What the shark's handheld shows.
    fn lcd(&self, model: &Model, ctx: &Ctx) -> Lcd;
    /// The middle of what has the focus, for the shark's eyes, if it isn't one of the buttons.
    fn watched(&self) -> Option<(f32, f32)> {
        None
    }
    /// The step's own button between Back and Continue, and whether it has the focus.
    fn extra(&self) -> Option<(&'static str, bool)> {
        None
    }
    /// Where that button was drawn, for the mouse.
    fn extra_at(&mut self, _r: Rect) {}
    /// What it says beside the buttons.
    fn note(&self, _model: &Model) -> String {
        String::new()
    }
    /// The hints between A's and Continue's: Continue and Back are added after them.
    fn hints(&self, model: &Model) -> Vec<Hint>;
    /// Which of the bottom buttons has focus, if one does.
    fn focused_button(&self) -> Option<Button>;
    /// Runs just before Finish writes the Config; `Err` shows why and keeps the step, writing no
    /// Config (default: nothing to do).
    fn before_finish(&mut self, _model: &Model, _ctx: &mut Ctx) -> Result<(), String> {
        Ok(())
    }
    /// Whether a text field is open: it then takes all input and its hints, and the bottom
    /// buttons are hidden.
    fn text_input(&self) -> bool {
        false
    }
    /// Whether the keyboard types into a field on the step itself, its buttons still shown: Setup
    /// is then in text mode, so printable keys, Backspace and Ctrl+V reach the step as text, Enter
    /// goes on and Esc goes back.
    fn types_in_place(&self) -> bool {
        false
    }
    /// Whether the step has work pending that screenshot mode should wait for: a Core download.
    fn busy(&self) -> bool {
        false
    }
}

pub struct Setup {
    model: Model,
    /// Every step in order; its position gives its number.
    steps: Vec<Box<dyn Step>>,
    at: usize,
    buttons: Vec<(Rect, Button)>,
    /// Why Finish couldn't write the Config, shown on the last step until it is left.
    error: Option<String>,
    /// What the player last used, as of the last frame, for the Continue hint.
    kind: InputKind,
}

impl Setup {
    /// Setup proposing `games_root` as the Games Root: `~/Games`, or a folder under `--data-dir` in
    /// screenshot mode, so no smoke run makes folders in the real one.
    pub fn new(games_root: PathBuf) -> Setup {
        Setup {
            model: Model::new(games_root),
            steps: vec![
                Box::new(systems::Systems::new()),
                Box::new(emulators::Install::new()),
                Box::new(folders::Folders::new()),
                Box::new(cores::Cores::new()),
                Box::new(key::Key::new()),
            ],
            at: 0,
            buttons: Vec::new(),
            error: None,
            kind: InputKind::Controller,
        }
    }

    /// The Games Root the player chose; Finish writes it to the Config.
    pub fn games_root(&self) -> &Path {
        &self.model.games_root
    }

    /// The step shown, counted from 1.
    pub fn step(&self) -> usize {
        self.at + 1
    }

    /// The nearest step before or after `at` that applies to what is ticked.
    fn neighbour(&self, forward: bool) -> Option<usize> {
        let applies = |&i: &usize| self.steps[i].applies(&self.model);
        if forward {
            (self.at + 1..self.steps.len()).find(applies)
        } else {
            (0..self.at).rev().find(applies)
        }
    }

    fn go(&mut self, go: Go, ctx: &mut Ctx) -> Transition {
        let next = match go {
            Go::Stay => return Transition::None,
            Go::Back => match self.neighbour(false) {
                Some(i) => i,
                None => return Transition::Quit,
            },
            Go::Next if self.steps[self.at].can_continue(&self.model) => match self.neighbour(true) {
                Some(i) => i,
                None => {
                    self.finish(ctx);
                    return Transition::None;
                }
            },
            Go::Next => return Transition::None,
        };
        self.steps[self.at].leave();
        self.at = next;
        self.error = None;
        self.steps[next].enter(&self.model, ctx);
        Transition::None
    }

    /// Writes the Config with the chosen Games Root and asks `app.rs` to switch to Home, or shows
    /// why it couldn't and stays. First gives the current step a chance to object (the key step
    /// saving a bad or unwritable SteamGridDB key, say), then opens the library in the data dir,
    /// writing no Config if either fails: a Config left behind would skip Setup at the next start,
    /// which would then fail the same way.
    fn finish(&mut self, ctx: &mut Ctx) {
        if let Err(e) = self.steps[self.at].before_finish(&self.model, ctx) {
            self.error = Some(e);
            return;
        }
        match Library::open_in(&ctx.data_dir) {
            // `app.rs` opens it again, as a start with this Config does.
            Ok(library) => ctx.library = library,
            Err(DbError::CreateDir(dir, e)) => {
                let reason = folders::reason(&e);
                self.error = Some(format!(
                    "Can't create the library's folder {}: {reason}",
                    dir.display()
                ));
                return;
            }
            Err(e) => {
                self.error = Some(format!("Can't open the library: {e}"));
                return;
            }
        }
        let config = Config {
            games_root: self.model.games_root.clone(),
        };
        match config::save(&ctx.config_path, &config) {
            Ok(()) => {
                self.error = None;
                ctx.setup_finished = Some(config);
            }
            Err(ConfigError::Write(_, e)) => {
                self.error = Some(format!("Can't write the Config: {}", folders::reason(&e)));
            }
            Err(e) => self.error = Some(format!("Can't write the Config: {e}")),
        }
    }

    /// The label of the button that goes on: Finish on the last step.
    fn continue_label(&self) -> &'static str {
        if self.neighbour(true).is_some() {
            "Continue"
        } else {
            "Finish"
        }
    }

    fn back_label(&self) -> &'static str {
        if self.neighbour(false).is_some() {
            "Back"
        } else {
            "Quit"
        }
    }
}

impl Setup {
    fn draw_step(&mut self, gfx: &mut Gfx<'_>, ctx: &Ctx, look: Palette) {
        const MARK: (f32, f32) = (46.0, 24.0);
        const MARK_GAP: f32 = 10.0;
        let marks_w = self.steps.len() as f32 * (MARK.0 + MARK_GAP) - MARK_GAP;
        let mut x = desk::LEFT + desk::WIDTH - marks_w;
        for i in 0..self.steps.len() {
            let fill = if i <= self.at { desk::RED } else { look.paper };
            let r = Rect::new(x, desk::TOP + 23.0, MARK.0, MARK.1);
            bay::panel(gfx, r, 4.0, look.ink, fill);
            x += MARK.0 + MARK_GAP;
        }

        let step = &mut self.steps[self.at];
        let y = desk::heading(gfx, look, step.title(), desk::WIDTH - marks_w - 30.0);
        let place = (desk::LEFT, y);
        let text = step.explanation();
        desk::lines(gfx, place, desk::WIDTH, 2, desk::lead(look), text);
        step.draw(gfx, &self.model, ctx, look);

        let (back, on) = (self.back_label(), self.continue_label());
        let step = &mut self.steps[self.at];
        let (focused, extra) = (step.focused_button(), step.extra());
        let y = buttons_y();
        let is_back = focused == Some(Button::Back);
        let back = desk::button(gfx, (desk::LEFT, y), look, back, is_back);
        let mut x = back.x + back.w + BUTTON_GAP;
        if let Some((label, chosen)) = extra {
            let r = desk::button(gfx, (x, y), look, label, chosen);
            step.extra_at(r);
            x += r.w + BUTTON_GAP;
        }
        let is_on = focused == Some(Button::Continue);
        let mut next = Rect::default();
        desk::faded(gfx, step.can_continue(&self.model), |gfx| {
            next = desk::button(gfx, (x, y), look, on, is_on);
        });
        x += next.w + BUTTON_GAP;
        let style = words(28, Weight::SemiBold, look.ink);
        let base = gfx.baseline(y, BUTTON_H, style);
        let room = desk::LEFT + desk::WIDTH - x - 10.0;
        let note = ellipsize(&step.note(&self.model), room, |s| gfx.measure(s, style));
        gfx.text(x + 10.0, base, &note, style, Align::Left);
        if let Some(error) = &self.error {
            // Over what the step shows, right above the buttons.
            const H: f32 = 132.0;
            let r = Rect::new(desk::LEFT, y - H - BUTTON_GAP, desk::WIDTH, H);
            desk::note(gfx, r, desk::CHOSEN, error);
        }
        self.buttons = vec![(back, Button::Back), (next, Button::Continue)];
    }
}

impl Screen for Setup {
    fn title(&self) -> &str {
        "First-run Setup"
    }

    fn handle(&mut self, input: Input, ctx: &mut Ctx) -> Transition {
        let go = match input {
            _ if self.steps[self.at].text_input() => self.steps[self.at].handle(input, &mut self.model, ctx),
            Input::Action(Action::Back) | Input::Pointer(Pointer::Back) => Go::Back,
            // + outside a text field: Start on a controller arrives as Settings. Ctrl+comma on the
            // keyboard too, though no hint shows it.
            Input::Action(Action::Settings) => Go::Next,
            // Enter in a field the keyboard types into in place.
            Input::Action(Action::Start) => Go::Next,
            Input::Pointer(Pointer::Click { x, y }) if hit(&self.buttons, x, y).is_some() => {
                match hit(&self.buttons, x, y).unwrap() {
                    Button::Back => Go::Back,
                    Button::Continue => Go::Next,
                }
            }
            _ => self.steps[self.at].handle(input, &mut self.model, ctx),
        };
        self.go(go, ctx)
    }

    fn tick(&mut self, ctx: &mut Ctx) -> Transition {
        self.kind = ctx.input_kind;
        self.steps[self.at].tick(&self.model, ctx);
        Transition::None
    }

    fn draw(&mut self, gfx: &mut Gfx<'_>, ctx: &Ctx) {
        self.kind = ctx.input_kind;
        if self.steps[self.at].text_input() {
            self.buttons.clear();
            return self.steps[self.at].draw_entry(gfx, ctx);
        }
        let step = &self.steps[self.at];
        let shown = Shown::Lcd(step.lcd(&self.model, ctx));
        let at = (step.watched()).unwrap_or((desk::LEFT + 330.0, buttons_y() + BUTTON_H / 2.0));
        let moment = ctx.behind.desk(ctx, &shown, at);
        behind::draw_desk(gfx, ctx, &moment.frame, &shown);
        gfx.with_layer(moment.words, |gfx| self.draw_step(gfx, ctx, moment.look));
    }

    /// The step's hints, then Continue and Back. Continue is + on a controller; on the keyboard it
    /// is Enter in a field typed into in place, Confirm on the focused Continue, and otherwise not
    /// shown, as Enter acts on the focus.
    fn hints(&self) -> Vec<Hint> {
        let step = &self.steps[self.at];
        let mut hints = step.hints(&self.model);
        if step.text_input() {
            return hints;
        }
        if step.can_continue(&self.model) {
            let label = self.continue_label();
            match self.kind {
                InputKind::Controller => hints.push(Hint::new(&[Action::Settings], label)),
                InputKind::Keyboard if step.types_in_place() => {
                    hints.push(Hint::new(&[Action::Start], label))
                }
                InputKind::Keyboard if step.focused_button() == Some(Button::Continue) => {
                    hints.push(Hint::new(&[Action::Confirm], label))
                }
                InputKind::Keyboard => {}
            }
        }
        hints.push(Hint::new(&[Action::Back], self.back_label()));
        hints
    }

    fn busy(&self) -> bool {
        self.steps[self.at].busy()
    }

    fn text_input(&self) -> bool {
        self.steps[self.at].text_input() || self.steps[self.at].types_in_place()
    }
}

/// A square in `colour` with a line round it, `size` across, at (`x`, `y`), ticked or not.
fn mark(gfx: &mut Gfx<'_>, (x, y): (f32, f32), size: f32, colour: Colour, look: Palette, ticked: bool) {
    let r = Rect::new(x, y, size, size);
    gfx.fill_rect(r.inset(-3.0), look.ink);
    gfx.fill_rect(r, colour);
    if ticked {
        desk::tick(gfx, x + size * 0.16, y + size / 2.0, size * 0.68, bay::WHITE);
    }
}

/// Draws a System's name with smaller words after it, and its state at the right, on a plate at `r`.
fn draw_state(
    gfx: &mut Gfx<'_>,
    r: Rect,
    look: Palette,
    chosen: bool,
    (colour, name, small): (u32, &str, &str),
    (state, warn): (&str, bool),
) {
    const PAD: f32 = 22.0;
    const MARK: f32 = 30.0;
    let on = desk::plate(gfx, r, look, chosen);
    let y = r.y + (r.h - MARK) / 2.0;
    mark(gfx, (r.x + PAD, y), MARK, Colour::hex(colour), on, false);
    let ink = if warn && !chosen { desk::RED } else { on.ink };
    let style = words(24, Weight::ExtraBold, ink);
    let base = gfx.baseline(r.y, r.h, style);
    let right = r.x + r.w - PAD;
    let state_w = gfx.text(right, base, state, style, Align::Right);
    let x = r.x + PAD + MARK + 16.0;
    let room = right - state_w - 16.0 - x;
    let style = words(25, Weight::Bold, on.ink);
    let name = ellipsize(name, room, |s| gfx.measure(s, style));
    let w = gfx.text(x, base, &name, style, Align::Left) + 12.0;
    let style = words(22, Weight::Medium, on.soft);
    // Only as much as there is a word's room for.
    if room - w > 60.0 {
        let small = ellipsize(small, room - w, |s| gfx.measure(s, style));
        gfx.text(x + w, base, &small, style, Align::Left);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn act(setup: &mut Setup, ctx: &mut Ctx, action: Action) -> Transition {
        setup.handle(Input::Action(action), ctx)
    }

    #[test]
    fn the_proposed_games_root_is_the_one_passed_in() {
        let root = tempfile::tempdir().unwrap();
        let setup = Setup::new(root.path().join("Games"));
        assert_eq!(setup.games_root(), root.path().join("Games"));
    }

    /// Setup on its last step with NES ticked and its folders made under `root`, the Config to be
    /// written at `config_path`. NES's Core is installed in a data dir beside `root`, so the Cores
    /// step downloads nothing.
    fn on_last_step(root: &Path, config_path: &Path) -> (Setup, Ctx) {
        let mut ctx = Ctx::empty();
        ctx.config_path = config_path.to_path_buf();
        ctx.data_dir = root.with_file_name("data");
        let mesen = crate::cores::installed_path(&ctx.data_dir, &crate::cores::MESEN);
        std::fs::create_dir_all(mesen.parent().unwrap()).unwrap();
        std::fs::write(mesen, b"dummy").unwrap();
        ctx.start_download = Box::new(|_, _| panic!("Mesen is already installed"));
        let mut setup = Setup::new(root.to_path_buf());
        act(&mut setup, &mut ctx, Action::Confirm);
        act(&mut setup, &mut ctx, Action::Settings);
        assert_eq!(setup.step(), 3);
        act(&mut setup, &mut ctx, Action::Confirm);
        act(&mut setup, &mut ctx, Action::Settings);
        assert_eq!(setup.step(), 4);
        assert_eq!(setup.continue_label(), "Continue");
        act(&mut setup, &mut ctx, Action::Confirm);
        assert_eq!(setup.step(), 5, "A on a later step's focused Continue goes on");
        (setup, ctx)
    }

    #[test]
    fn finish_writes_the_config_with_the_chosen_games_root_and_asks_for_home() {
        let dir = tempfile::tempdir().unwrap();
        let (root, path) = (dir.path().join("Games"), dir.path().join("config/config.toml"));
        let (mut setup, mut ctx) = on_last_step(&root, &path);
        assert_eq!(setup.continue_label(), "Finish");
        assert!(setup.hints().iter().any(|h| h.text == "Finish"));
        assert!(!path.exists(), "no step before Finish writes the Config");
        assert_eq!(ctx.setup_finished, None);

        assert!(matches!(
            act(&mut setup, &mut ctx, Action::Settings),
            Transition::None
        ));
        let config = Config {
            games_root: root.clone(),
        };
        assert_eq!(config::load(&path).unwrap(), Some(config.clone()));
        assert_eq!(ctx.setup_finished, Some(config));
        assert_eq!(setup.error, None);
    }

    #[test]
    fn a_config_that_cannot_be_written_shows_why_and_stays() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("file");
        std::fs::write(&file, b"").unwrap();
        let (mut setup, mut ctx) = on_last_step(&dir.path().join("Games"), &file.join("config.toml"));
        act(&mut setup, &mut ctx, Action::Settings);
        assert_eq!(setup.step(), 5);
        assert_eq!(ctx.setup_finished, None);
        assert_eq!(
            setup.error.as_deref(),
            Some("Can't write the Config: Not a directory")
        );

        act(&mut setup, &mut ctx, Action::Back);
        assert_eq!(
            (setup.step(), setup.error.as_deref()),
            (4, None),
            "leaving the step clears it"
        );
    }

    /// #48: Finish with a data dir that can't be made (its parent is a file) writes no Config, so
    /// the next start shows Setup again, and Setup stays with why, for Finish to be pressed again.
    #[test]
    fn a_library_that_cannot_be_opened_writes_no_config_and_stays() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("file");
        std::fs::write(&file, b"").unwrap();
        let path = dir.path().join("config.toml");
        let (mut setup, mut ctx) = on_last_step(&dir.path().join("Games"), &path);
        ctx.data_dir = file.join("data");
        act(&mut setup, &mut ctx, Action::Settings);
        assert!(!path.exists(), "no Config is left behind");
        assert_eq!((setup.step(), &ctx.setup_finished), (5, &None));
        let expected = format!(
            "Can't create the library's folder {}: Not a directory",
            ctx.data_dir.display()
        );
        assert_eq!(setup.error, Some(expected));

        ctx.data_dir = dir.path().join("data");
        act(&mut setup, &mut ctx, Action::Settings);
        assert!(
            ctx.setup_finished.is_some(),
            "Finish works once the data dir can be made"
        );
        assert!(path.exists());
        assert_eq!(setup.error, None);
    }

    #[test]
    fn back_on_the_first_step_quits() {
        let ctx = &mut Ctx::empty();
        let mut setup = Setup::new(PathBuf::from("/g"));
        assert_eq!(setup.back_label(), "Quit");
        assert!(matches!(act(&mut setup, ctx, Action::Back), Transition::Quit));
        let back = setup.handle(Input::Pointer(Pointer::Back), ctx);
        assert!(matches!(back, Transition::Quit), "the mouse Back button too");
    }

    #[test]
    fn continue_needs_a_ticked_system_then_back_returns() {
        let ctx = &mut Ctx::empty();
        let mut setup = Setup::new(PathBuf::from("/g"));
        assert!(!setup.hints().iter().any(|h| h.text == "Continue"));
        act(&mut setup, ctx, Action::Settings);
        assert_eq!(setup.step(), 1, "nothing ticked yet");

        act(&mut setup, ctx, Action::Confirm);
        act(&mut setup, ctx, Action::Settings);
        assert_eq!(setup.step(), 3, "NES needs no emulator, so step 2 is passed over");
        assert_eq!(setup.back_label(), "Back");
        assert!(matches!(act(&mut setup, ctx, Action::Back), Transition::None));
        assert_eq!(setup.step(), 1);
        let ticked: Vec<_> = setup.model.ticked().map(|s| s.id).collect();
        assert_eq!(ticked, ["nes"], "the ticks survive going back");
    }

    /// Enter ticks the focused tile on step 1, so on the keyboard no hint offers Continue there,
    /// and none shows Ctrl+comma.
    #[test]
    fn on_the_keyboard_no_hint_shows_ctrl_comma() {
        let ctx = &mut Ctx::empty();
        ctx.input_kind = InputKind::Keyboard;
        let mut setup = Setup::new(PathBuf::from("/g"));
        setup.tick(ctx);
        act(&mut setup, ctx, Action::Confirm);
        assert_eq!(setup.step(), 1, "Enter ticks the tile");
        let hints = setup.hints();
        assert!(
            hints.iter().all(|h| !h.actions.contains(&Action::Settings)),
            "{hints:?}"
        );
        assert!(hints.iter().all(|h| h.text != "Continue"), "{hints:?}");
    }
}
