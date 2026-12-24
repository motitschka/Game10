//! Step 3, "Make your folders": the Games Root, with Change, and the folders Panthalassa finds Games in,
//! one per ticked System plus `bios/`, which "Create folders" makes. Continue works once every folder is there.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::{Button, CONTENT_Y, Go, Model, Step, mark};
use crate::config;
use crate::ctx::Ctx;
use crate::screens::behind::{self, Shown, Typing};
use crate::screens::home::tilde;
use crate::ui::bay::{NAVY, Palette, words};
use crate::ui::desk::{self, ROW_H, Words};
use crate::ui::gfx::{Align, Gfx};
use crate::ui::input::{Action, Input, InputKind, Pointer};
use crate::ui::lcd::{Icon, Lcd};
use crate::ui::nav::Hint;
use crate::ui::text::Weight;
use crate::ui::text_entry::{Outcome, TextEntry};
use crate::ui::theme::Colour;
use crate::ui::{Rect, hit};

/// The most characters a typed Games Root can have, as Linux limits a path.
const MAX_PATH_CHARS: usize = 4096;
/// The folder list.
const COLS: usize = 4;
const PITCH: f32 = 46.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Focus {
    Change,
    Create,
    Button(Button),
}

/// A folder the step makes, with what it is for.
struct Folder {
    path: PathBuf,
    colour: Colour,
}

/// The folders for what is ticked: one per ticked System in System Order, then `bios/`.
fn folders(model: &Model) -> Vec<Folder> {
    let root = &model.games_root;
    model
        .ticked()
        .map(|system| Folder {
            path: root.join(system.id),
            colour: Colour::hex(system.colour),
        })
        .chain([Folder {
            path: root.join("bios"),
            colour: NAVY,
        }])
        .collect()
}

/// How many of the folders are made.
fn made(model: &Model) -> usize {
    folders(model)
        .iter()
        .filter(|f| model.made.contains(&f.path))
        .count()
}

/// Why making a folder failed, without the "(os error n)" the system adds.
pub(super) fn reason(e: &io::Error) -> String {
    let text = e.to_string();
    match text.find(" (os error") {
        Some(end) => text[..end].to_owned(),
        None => text,
    }
}

/// The end of `text` that fits in `max_w`, after "…" when some of its start is cut, so a long
/// path keeps the folder it ends in.
fn trim_start(text: &str, max_w: f32, mut measure: impl FnMut(&str) -> f32) -> String {
    if measure(text) <= max_w {
        return text.to_owned();
    }
    for (i, _) in text.char_indices().skip(1) {
        let trimmed = format!("…{}", &text[i..]);
        if measure(&trimmed) <= max_w {
            return trimmed;
        }
    }
    "…".to_owned()
}

pub struct Folders {
    focus: Focus,
    /// The Games Root being typed, while Change is open.
    entry: Option<TextEntry>,
    /// Why the typed Games Root wasn't taken, shown under the field until it is closed.
    entry_error: Option<&'static str>,
    /// Why each folder that failed on the last "Create folders" wasn't made.
    errors: Vec<(PathBuf, String)>,
    /// What the player last used, as of the last frame, for the text field's hints.
    kind: InputKind,
    /// Where Change and "Create folders" were drawn, for the mouse.
    hits: Vec<(Rect, Focus)>,
}

impl Folders {
    pub fn new() -> Folders {
        Folders {
            focus: Focus::Create,
            entry: None,
            entry_error: None,
            errors: Vec::new(),
            kind: InputKind::Controller,
            hits: Vec::new(),
        }
    }

    /// Makes every folder, recording in the Model the ones that are there afterwards.
    fn create(&mut self, model: &mut Model) {
        self.errors.clear();
        for folder in folders(model) {
            match fs::create_dir_all(&folder.path) {
                Ok(()) if model.made.contains(&folder.path) => {}
                Ok(()) => model.made.push(folder.path),
                Err(e) => self.errors.push((folder.path, reason(&e))),
            }
        }
        if self.errors.is_empty() {
            self.focus = Focus::Button(Button::Continue);
        }
    }

    fn error(&self, path: &Path) -> Option<&str> {
        self.errors
            .iter()
            .find(|(p, _)| p == path)
            .map(|(_, e)| e.as_str())
    }

    /// Takes the typed Games Root, `~` standing for the home folder. An empty field stays open, and
    /// so does a relative path, saying why.
    fn save(&mut self, model: &mut Model) {
        let typed = self.entry.as_ref().map_or("", |e| e.text()).trim();
        if typed.is_empty() {
            return;
        }
        let root = config::expand_home(typed);
        if root.is_relative() {
            self.entry_error = Some("Use a full path, starting with / or ~");
            return;
        }
        model.games_root = root;
        model.made.clear();
        self.errors.clear();
        self.close_entry();
        self.focus = Focus::Create;
    }

    fn close_entry(&mut self) {
        self.entry = None;
        self.entry_error = None;
    }

    fn move_focus(&mut self, action: Action) {
        self.focus = match (self.focus, action) {
            (Focus::Change, Action::Down) => Focus::Create,
            (Focus::Create, Action::Up) => Focus::Change,
            (Focus::Create, Action::Down | Action::Right) => Focus::Button(Button::Continue),
            (Focus::Button(Button::Back), Action::Right) => Focus::Button(Button::Continue),
            (Focus::Button(Button::Continue), Action::Left) => Focus::Button(Button::Back),
            (Focus::Button(_), Action::Up) => Focus::Create,
            (focus, _) => focus,
        };
    }

    fn confirm(&mut self, model: &mut Model) -> Go {
        match self.focus {
            Focus::Change => {
                let shown = tilde(&model.games_root, dirs::home_dir().as_deref());
                self.entry = Some(TextEntry::new(&shown, MAX_PATH_CHARS));
            }
            Focus::Create => self.create(model),
            Focus::Button(Button::Back) => return Go::Back,
            Focus::Button(Button::Continue) => return Go::Next,
        }
        Go::Stay
    }

    /// The folder list from `y` down, in rows. Returns its bottom.
    fn draw_list(&self, gfx: &mut Gfx<'_>, model: &Model, look: Palette, y: f32) -> f32 {
        const MARK: f32 = 26.0;
        let folders = folders(model);
        let home = dirs::home_dir();
        let col_w = desk::WIDTH / COLS as f32;
        for (i, folder) in folders.iter().enumerate() {
            let x = desk::LEFT + 4.0 + (i % COLS) as f32 * col_w;
            let y = y + (i / COLS) as f32 * PITCH;
            let at = (x, y + (PITCH - MARK) / 2.0);
            let made = model.made.contains(&folder.path);
            mark(gfx, at, MARK, folder.colour, look, made);
            let failed = self.error(&folder.path).is_some();
            let ink = if failed { desk::RED } else { look.ink };
            let style = words(25, Weight::SemiBold, ink);
            let shown = tilde(&folder.path, home.as_deref());
            let shown = trim_start(&shown, col_w - MARK - 34.0, |s| gfx.measure(s, style));
            let base = gfx.baseline(y, PITCH, style);
            gfx.text(x + MARK + 14.0, base, &shown, style, Align::Left);
        }
        y + folders.len().div_ceil(COLS) as f32 * PITCH
    }

    /// Why folders couldn't be made: the first one's reason, and how many more there are.
    fn failure(&self) -> Option<String> {
        let (path, why) = self.errors.first()?;
        let path = tilde(path, dirs::home_dir().as_deref());
        Some(match self.errors.len() {
            1 => format!("Can't make {path}: {why}"),
            n => format!("Can't make {path}: {why}. The same goes for {} more.", n - 1),
        })
    }
}

impl Step for Folders {
    fn title(&self) -> &'static str {
        "Make your folders"
    }

    fn explanation(&self) -> &'static str {
        "Panthalassa finds Games by the folder they're in. Folders you already have stay as they are."
    }

    fn enter(&mut self, model: &Model, _: &mut Ctx) {
        self.close_entry();
        self.errors.clear();
        self.focus = if self.can_continue(model) {
            Focus::Button(Button::Continue)
        } else {
            Focus::Create
        };
    }

    fn can_continue(&self, model: &Model) -> bool {
        made(model) == folders(model).len()
    }

    fn handle(&mut self, input: Input, model: &mut Model, _: &mut Ctx) -> Go {
        if let Some(entry) = &mut self.entry {
            match entry.handle(input) {
                Outcome::Submit => self.save(model),
                Outcome::Cancel => self.close_entry(),
                Outcome::None | Outcome::Changed => {}
            }
            return Go::Stay;
        }
        match input {
            Input::Action(Action::Confirm) => return self.confirm(model),
            Input::Action(action) if action.is_direction() => self.move_focus(action),
            Input::Pointer(Pointer::Move { x, y }) => {
                if let Some(focus) = hit(&self.hits, x, y) {
                    self.focus = focus;
                }
            }
            Input::Pointer(Pointer::Click { x, y }) => {
                if let Some(focus) = hit(&self.hits, x, y) {
                    self.focus = focus;
                    return self.confirm(model);
                }
            }
            _ => {}
        }
        Go::Stay
    }

    fn draw(&mut self, gfx: &mut Gfx<'_>, model: &Model, ctx: &Ctx, look: Palette) {
        self.kind = ctx.input_kind;
        self.hits.clear();
        let r = Rect::new(desk::LEFT, CONTENT_Y, desk::WIDTH, ROW_H);
        let on = desk::plate(gfx, r, look, self.focus == Focus::Change);
        let style = words(29, Weight::ExtraBold, on.ink);
        let root = tilde(&model.games_root, dirs::home_dir().as_deref());
        // A long path keeps the folder it ends in.
        let root = trim_start(&root, 600.0, |s| gfx.measure(s, style));
        let row = Words {
            name: "Games Root",
            sub: "Choose to use another place",
            value: &root,
            ..Words::default()
        };
        desk::row_words(gfx, r, on, row);
        self.hits.push((r, Focus::Change));

        let y = self.draw_list(gfx, model, look, r.y + r.h + 20.0) + 24.0;
        let done = self.can_continue(model);
        let label = if done { "Folders created" } else { "Create folders" };
        let mut button = Rect::default();
        desk::faded(gfx, !done || self.focus == Focus::Create, |gfx| {
            let chosen = self.focus == Focus::Create;
            button = desk::button(gfx, (desk::LEFT, y), look, label, chosen);
        });
        self.hits.push((button, Focus::Create));
        if let Some(failure) = self.failure() {
            let x = button.x + button.w + desk::BUTTON_GAP;
            let r = Rect::new(x, y, desk::LEFT + desk::WIDTH - x, 0.0);
            desk::note(gfx, r, desk::CHOSEN, &failure);
        }
    }

    fn draw_entry(&mut self, gfx: &mut Gfx<'_>, ctx: &Ctx) {
        self.kind = ctx.input_kind;
        let Some(entry) = &mut self.entry else {
            return;
        };
        let typing = Typing {
            title: "Games Root",
            shown: Shown::Lcd(Lcd::icon(Icon::Folder, "Games Root", "")),
            placeholder: "~/Games",
            masked: false,
            line: "Every System gets its own folder in it.",
            count: "",
            error: self.entry_error,
        };
        behind::draw_typing(gfx, ctx, entry, &typing);
    }

    fn lcd(&self, model: &Model, _: &Ctx) -> Lcd {
        let (made, all) = (made(model), folders(model).len());
        if made == all {
            Lcd::icon(Icon::Tick, "All there", "")
        } else {
            let one = if all == 1 { "folder" } else { "folders" };
            Lcd::icon(Icon::Folder, format!("{all} {one}"), "")
        }
    }

    fn watched(&self) -> Option<(f32, f32)> {
        let (r, _) = self.hits.iter().find(|(_, focus)| *focus == self.focus)?;
        Some((r.x + r.w / 2.0, r.y + r.h / 2.0))
    }

    fn hints(&self, _: &Model) -> Vec<Hint> {
        match self.entry {
            Some(_) => TextEntry::hints(self.kind, "Save"),
            None => vec![Hint::new(&[Action::Confirm], "Choose")],
        }
    }

    fn focused_button(&self) -> Option<Button> {
        match self.focus {
            Focus::Button(b) => Some(b),
            _ => None,
        }
    }

    fn text_input(&self) -> bool {
        self.entry.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::super::Setup;
    use super::super::tests::act;
    use super::*;
    use crate::systems::SYSTEMS;
    use crate::ui::input::TextInput;
    use crate::ui::nav::Screen;

    /// Setup on step 1 with `ids` ticked and the Games Root at `root`.
    fn ticking(root: &Path, ids: &[&str]) -> Setup {
        let mut setup = Setup::new(root.to_path_buf());
        for (i, system) in SYSTEMS.iter().enumerate() {
            setup.model.ticked[i] = ids.contains(&system.id);
        }
        setup
    }

    /// Setup on step 3, Embedded Systems only being ticked. The Cores step after it gets downloads
    /// that never run on their own, in a data dir under `root` that nothing writes.
    fn on_folders(root: &Path, ids: &[&str]) -> (Setup, Ctx) {
        let mut ctx = Ctx::empty();
        ctx.data_dir = root.join("data");
        ctx.start_download = Box::new(|_, _| crate::cores::testing::manual().0);
        ctx.start_assets_download = Box::new(|_, _| crate::cores::testing::manual().0);
        let mut setup = ticking(root, ids);
        act(&mut setup, &mut ctx, Action::Settings);
        assert_eq!(setup.step(), 3);
        (setup, ctx)
    }

    /// Opens Change, which Up twice reaches from anywhere, erases the path and types `text`,
    /// without finishing.
    fn type_root(setup: &mut Setup, ctx: &mut Ctx, text: &str) {
        act(setup, ctx, Action::Up);
        act(setup, ctx, Action::Up);
        act(setup, ctx, Action::Confirm);
        assert!(setup.text_input(), "Change opens the field");
        // More than the temp paths' length.
        for _ in 0..200 {
            setup.handle(Input::Text(TextInput::Backspace), ctx);
        }
        for ch in text.chars() {
            setup.handle(Input::Text(TextInput::Char(ch)), ctx);
        }
    }

    #[test]
    fn the_folders_are_the_ticked_systems_in_system_order_then_bios() {
        let root = tempfile::tempdir().unwrap();
        let setup = ticking(root.path(), &["psp", "nes", "gc", "gba"]);
        let listed: Vec<_> = folders(&setup.model).into_iter().map(|f| f.path).collect();
        let at = |id: &str| root.path().join(id);
        assert_eq!(listed, [at("nes"), at("gba"), at("gc"), at("psp"), at("bios"),]);
    }

    #[test]
    fn create_makes_the_folders_and_leaves_existing_ones_as_they_are() {
        let root = tempfile::tempdir().unwrap();
        let games = root.path().join("Games");
        fs::create_dir_all(games.join("nes")).unwrap();
        fs::write(games.join("nes/Kept.nes"), b"").unwrap();
        let (mut setup, mut ctx) = on_folders(&games, &["nes", "snes"]);
        assert!(setup.hints().iter().any(|h| h.text == "Choose"));
        act(&mut setup, &mut ctx, Action::Confirm);
        for id in ["nes", "snes", "bios"] {
            assert!(games.join(id).is_dir(), "{id}");
        }
        assert!(games.join("nes/Kept.nes").is_file());
        assert_eq!(made(&setup.model), 3);
        assert!(setup.steps[setup.at].can_continue(&setup.model));
        assert_eq!(setup.steps[setup.at].focused_button(), Some(Button::Continue));

        act(&mut setup, &mut ctx, Action::Up);
        act(&mut setup, &mut ctx, Action::Confirm);
        assert_eq!(made(&setup.model), 3, "creating them again is fine");
    }

    #[test]
    fn create_makes_the_switch_2_and_ps5_folders_when_ticked() {
        let root = tempfile::tempdir().unwrap();
        let games = root.path().join("Games");
        let (mut setup, mut ctx) = on_folders(&games, &["switch2", "ps5"]);
        act(&mut setup, &mut ctx, Action::Confirm);
        for id in ["switch2", "ps5", "bios"] {
            assert!(games.join(id).is_dir(), "{id}");
        }
        assert_eq!(made(&setup.model), 3);
    }

    #[test]
    fn continue_waits_for_the_folders_and_back_and_forward_keep_them() {
        let root = tempfile::tempdir().unwrap();
        let (mut setup, mut ctx) = on_folders(root.path(), &["gba"]);
        assert!(!setup.hints().iter().any(|h| h.text == "Continue"));
        act(&mut setup, &mut ctx, Action::Settings);
        act(&mut setup, &mut ctx, Action::Down);
        act(&mut setup, &mut ctx, Action::Confirm);
        assert_eq!(setup.step(), 3, "neither + nor the Continue button go on");

        act(&mut setup, &mut ctx, Action::Up);
        act(&mut setup, &mut ctx, Action::Confirm);
        assert!(setup.hints().iter().any(|h| h.text == "Continue"));
        act(&mut setup, &mut ctx, Action::Back);
        act(&mut setup, &mut ctx, Action::Settings);
        assert_eq!(setup.step(), 3);
        assert_eq!(setup.steps[setup.at].focused_button(), Some(Button::Continue));
        act(&mut setup, &mut ctx, Action::Settings);
        assert_eq!(setup.step(), 4);
        act(&mut setup, &mut ctx, Action::Back);
        assert_eq!(setup.step(), 3, "still made");
        assert!(setup.steps[setup.at].can_continue(&setup.model));

        act(&mut setup, &mut ctx, Action::Back);
        act(&mut setup, &mut ctx, Action::Right);
        act(&mut setup, &mut ctx, Action::Confirm);
        act(&mut setup, &mut ctx, Action::Settings);
        assert_eq!(setup.step(), 3, "a newly ticked System's folder isn't made yet");
        assert!(!setup.steps[setup.at].can_continue(&setup.model));
    }

    #[test]
    fn change_sets_the_games_root_and_clears_the_made_folders() {
        let root = tempfile::tempdir().unwrap();
        let (mut setup, mut ctx) = on_folders(&root.path().join("Games"), &["nes"]);
        act(&mut setup, &mut ctx, Action::Confirm);
        assert!(setup.steps[setup.at].can_continue(&setup.model));

        let other = root.path().join("Other");
        type_root(&mut setup, &mut ctx, other.to_str().unwrap());
        assert_eq!(
            setup.hints(),
            TextEntry::hints(InputKind::Controller, "Save"),
            "the field's hints alone"
        );
        act(&mut setup, &mut ctx, Action::Settings);
        assert_eq!(
            setup.step(),
            3,
            "the field's input is the field's, not the frame's"
        );
        act(&mut setup, &mut ctx, Action::Start);
        assert!(!setup.text_input());
        assert_eq!(setup.games_root(), other);
        assert_eq!(made(&setup.model), 0, "the new root's folders aren't made");
        assert!(!setup.steps[setup.at].can_continue(&setup.model));
        assert!(!other.exists(), "saving makes nothing");

        type_root(&mut setup, &mut ctx, "~/Somewhere/Games");
        act(&mut setup, &mut ctx, Action::Start);
        let home = dirs::home_dir().unwrap();
        assert_eq!(setup.games_root(), home.join("Somewhere/Games"));
    }

    #[test]
    fn cancelling_change_keeps_the_games_root_and_the_step() {
        let root = tempfile::tempdir().unwrap();
        let (mut setup, mut ctx) = on_folders(root.path(), &["nes"]);
        type_root(&mut setup, &mut ctx, "/elsewhere");
        act(&mut setup, &mut ctx, Action::Back);
        assert!(!setup.text_input());
        assert_eq!(setup.step(), 3, "B closes the field, not the step");
        assert_eq!(setup.games_root(), root.path());

        type_root(&mut setup, &mut ctx, "  ");
        act(&mut setup, &mut ctx, Action::Start);
        assert!(setup.text_input(), "an empty Games Root isn't taken");
        assert_eq!(setup.games_root(), root.path());
    }

    #[test]
    fn a_relative_games_root_is_refused_and_the_field_stays_open() {
        let root = tempfile::tempdir().unwrap();
        let (mut setup, mut ctx) = on_folders(root.path(), &["nes"]);
        for typed in ["Games", "./Games", "~Games"] {
            type_root(&mut setup, &mut ctx, typed);
            act(&mut setup, &mut ctx, Action::Start);
            assert!(setup.text_input(), "{typed:?} stays open");
            assert_eq!(setup.games_root(), root.path(), "{typed:?} isn't taken");
            act(&mut setup, &mut ctx, Action::Back);
        }

        let mut step = Folders::new();
        let mut model = Model::new(root.path().to_path_buf());
        step.entry = Some(TextEntry::new("Games", MAX_PATH_CHARS));
        step.save(&mut model);
        assert_eq!(step.entry_error, Some("Use a full path, starting with / or ~"));
        step.handle(Input::Action(Action::Back), &mut model, &mut ctx);
        assert_eq!(step.entry_error, None, "closing the field clears it");
        step.entry = Some(TextEntry::new("/mnt/Games", MAX_PATH_CHARS));
        step.save(&mut model);
        assert_eq!((step.entry.is_none(), step.entry_error), (true, None));
        assert_eq!(model.games_root, Path::new("/mnt/Games"));
    }

    #[test]
    fn a_folder_that_cannot_be_made_shows_why_and_blocks_continue() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("Games");
        fs::write(&file, b"").unwrap();
        let (mut setup, mut ctx) = on_folders(&file, &["nes"]);
        act(&mut setup, &mut ctx, Action::Confirm);
        act(&mut setup, &mut ctx, Action::Settings);
        assert_eq!(setup.step(), 3);
        assert_eq!(made(&setup.model), 0);

        let mut step = Folders::new();
        let mut model = Model::new(file.clone());
        step.create(&mut model);
        assert_eq!(step.error(&file.join("bios")), Some("Not a directory"));
        assert_eq!(step.focus, Focus::Create, "for trying again");
        assert!(!step.can_continue(&model));
    }

    #[test]
    fn a_long_path_is_trimmed_from_the_start() {
        let measure = |s: &str| s.chars().count() as f32;
        assert_eq!(trim_start("~/Games/nes/", 20.0, measure), "~/Games/nes/");
        assert_eq!(trim_start("/mnt/storage/Games/nes/", 10.0, measure), "…ames/nes/");
    }
}
