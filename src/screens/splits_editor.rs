//! The Splits editor (FR-RUN-2): adds, renames, moves and removes the Splits of one Category, after
//! `screen_splits_editor` in `design/generate_mockups.py`. Opened from the Speedrun Page.
//!
//! Every change is saved at once, like every other change to a Category. Nav can drop the screen
//! without asking it (the mouse Back button, Search, quitting), so changes kept for later could be
//! lost. A change that can't be saved isn't made either, and the player is told: the list always
//! shows what the file has. Each change is made to the file as it is now, so what another program
//! wrote meanwhile is kept, unless that changed the Splits: then the change is refused.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use super::confirm::Confirm;
use super::message::Message;
use super::options::draw_name_panel;
use super::speedrun::{Done, Outbox, Shown, count, draw_head, game_folder, heading, put, time_or_dash};
use crate::ctx::Ctx;
use crate::library::db::GameRow;
use crate::speedrun::files;
use crate::speedrun::{Category, CategoryError};
use crate::ui::gfx::{Align, Gfx, TextStyle};
use crate::ui::input::{Action, Input, InputKind, Pointer};
use crate::ui::nav::{Hint, Screen, Transition};
use crate::ui::scroll::Notches;
use crate::ui::text::Weight;
use crate::ui::text_entry::{Outcome, TextEntry};
use crate::ui::theme::{ACCENT, DIM, LINE, MUTED, SURFACE, SURFACE2, TEXT};
use crate::ui::{M, Rect, W, chrome, hit};

const MAX_NAME_CHARS: usize = 60;

const HEAD_Y: f32 = 336.0;
const LIST_Y: f32 = 352.0;
const LIST_W: f32 = 1040.0;
const ROW_H: f32 = 60.0;
const ROW_PITCH: f32 = 70.0;
const NAME_X: f32 = M + 70.0;
const NAME_W: f32 = 540.0;
/// Right edges of the Personal Best and Best Segment columns.
const PB_R: f32 = M + 820.0;
const BEST_R: f32 = M + 1000.0;
const NOTES_X: f32 = M + LIST_W + 64.0;

/// How many Splits fit at once, above the Add split row that always shows.
fn split_rows() -> usize {
    ((chrome::hintbar_top() - LIST_Y + ROW_PITCH - ROW_H) / ROW_PITCH) as usize - 1
}

fn row_rect(row: usize) -> Rect {
    Rect::new(M - 24.0, LIST_Y + row as f32 * ROW_PITCH, LIST_W + 24.0, ROW_H)
}

enum Edit {
    /// Adds a Split before the one at this place, or last.
    Add(usize, String),
    Rename(usize, String),
    Move(usize, usize),
    Remove(usize),
}

/// Why a change wasn't made.
#[derive(Debug)]
enum Refused {
    NotSaved(CategoryError),
    /// Another program changed the Splits since they were read.
    Changed,
}

impl From<CategoryError> for Refused {
    fn from(e: CategoryError) -> Refused {
        Refused::NotSaved(e)
    }
}

impl Refused {
    fn message(&self) -> Message {
        match self {
            Refused::NotSaved(e) => Message::new(
                "That didn't work",
                format!("The change can't be saved, so the Splits stay as they were: {e}"),
            ),
            Refused::Changed => Message::new(
                "The Splits changed meanwhile",
                "Another program changed this Category's file. Your last change was not made, and the list \
                 now shows the Splits in the file. Make the change again if you still want it.",
            ),
        }
    }
}

/// The Category as last read or saved and the place in its list, shared with the dialogs.
struct List {
    path: PathBuf,
    category: Category,
    /// The selected Split, or the Add split row after the last one.
    selected: usize,
    /// The first Split shown.
    top: usize,
    /// Why the change a dialog asked for wasn't made, until the player is told.
    refused: Option<Refused>,
    /// Tells the Speedrun Page to read the file again.
    done: Outbox,
}

impl List {
    fn len(&self) -> usize {
        self.category.splits().len()
    }

    fn last_top(&self) -> usize {
        self.len().saturating_sub(split_rows())
    }

    fn select(&mut self, at: usize) {
        self.selected = at.min(self.len());
        let first = (self.selected + 1).saturating_sub(split_rows());
        self.top = self
            .top
            .clamp(first, self.selected.max(first))
            .min(self.last_top());
    }

    /// Makes a change and saves it, or changes nothing.
    fn edit(&mut self, edit: Edit) -> Result<(), Refused> {
        let mut category = files::load(&self.path)?;
        if category.splits() != self.category.splits() {
            self.category = category;
            self.select(self.selected);
            return Err(Refused::Changed);
        }
        let select = match edit {
            Edit::Add(at, name) => category.add_split(at, &name).map(|()| at)?,
            Edit::Rename(at, name) => {
                category.rename_split(at, &name);
                at
            }
            Edit::Move(from, to) => category.move_split(from, to).map(|()| to)?,
            Edit::Remove(at) => {
                category.remove_split(at)?;
                at.min(category.splits().len() - 1)
            }
        };
        files::save(&self.path, &category).map_err(CategoryError::from)?;
        self.category = category;
        self.select(select);
        *self.done.borrow_mut() = Some(Done {
            path: self.path.clone(),
            error: None,
        });
        Ok(())
    }
}

pub struct SplitsEditor {
    game: GameRow,
    /// The Category's name.
    name: String,
    /// Its folder, as the note shows it.
    folder: String,
    list: Rc<RefCell<List>>,
    /// Where the selected Split's arrows were last drawn, with the action of each.
    arrows: Vec<(Rect, Action)>,
    notches: Notches,
}

impl SplitsEditor {
    /// Reads the Category at `path`, called `name` on the Speedrun Page, whose outbox is `done`.
    pub(super) fn open(
        game: GameRow,
        name: String,
        path: PathBuf,
        done: Outbox,
    ) -> Result<SplitsEditor, CategoryError> {
        let category = files::load(&path)?;
        let folder = path.parent().unwrap_or(&path);
        Ok(SplitsEditor {
            game,
            name,
            folder: format!("{}/", super::home::tilde(folder, dirs::home_dir().as_deref())),
            list: Rc::new(RefCell::new(List {
                path,
                category,
                selected: 0,
                top: 0,
                refused: None,
                done,
            })),
            arrows: Vec::new(),
            notches: Notches::default(),
        })
    }

    /// The Splits that show and the Add split row under them, each with its place.
    fn row_rects(&self) -> Vec<(Rect, usize)> {
        let list = self.list.borrow();
        let end = list.len().min(list.top + split_rows());
        let places = (list.top..end).chain([list.len()]);
        places.enumerate().map(|(row, at)| (row_rect(row), at)).collect()
    }

    /// Confirm on the row at `at`: renames that Split, or adds one at the end.
    fn choose(&self, at: usize) -> Transition {
        if at == self.list.borrow().len() {
            return Transition::Push(Box::new(self.add(at)));
        }
        Transition::Push(Box::new(self.rename(at)))
    }

    fn add(&self, at: usize) -> NameSplit {
        NameSplit::new(self.list.clone(), Naming::Add, at, &self.name)
    }

    fn rename(&self, at: usize) -> NameSplit {
        NameSplit::new(self.list.clone(), Naming::Rename, at, &self.name)
    }

    fn move_selected(&self, by: isize) -> Transition {
        let mut list = self.list.borrow_mut();
        let from = list.selected;
        match from.checked_add_signed(by) {
            Some(to) if from.max(to) < list.len() => told(list.edit(Edit::Move(from, to))),
            _ => Transition::None,
        }
    }

    fn remove_selected(&self) -> Transition {
        let mut list = self.list.borrow_mut();
        let at = list.selected;
        let Some(split) = list.category.splits().get(at) else {
            return Transition::None;
        };
        // Scrolled out of view, it is only shown: the player may not know which one is selected.
        if !(list.top..list.top + split_rows()).contains(&at) {
            list.select(at);
            return Transition::None;
        }
        if list.len() == 1 {
            let body = "A Category needs at least one Split. Rename this one, or add another first.";
            return Transition::Push(Box::new(Message::new("The last Split can't be removed", body)));
        }
        if split.has_times() {
            let title = format!("Remove “{}”?", split.name);
            return Transition::Push(Box::new(self.confirm_remove(at, title)));
        }
        told(list.edit(Edit::Remove(at)))
    }

    fn confirm_remove(&self, at: usize, title: String) -> Confirm {
        let list = self.list.clone();
        Confirm::hold(
            title,
            "Its times are deleted for good. Finished Runs are kept.",
            "Remove",
            "Hold to remove",
            move |_| {
                let mut list = list.borrow_mut();
                list.refused = list.edit(Edit::Remove(at)).err();
            },
        )
    }

    /// Whether Settings moved the Games Root while the editor was open: its file is under the old one.
    fn is_stale(&self, ctx: &Ctx) -> bool {
        self.list.borrow().path.parent() != Some(&game_folder(&self.game, ctx))
    }

    fn draw_split(&mut self, gfx: &mut Gfx<'_>, r: Rect, at: usize) {
        let list = self.list.borrow();
        let split = &list.category.splits()[at];
        let selected = at == list.selected;
        let weight = if selected { Weight::Bold } else { Weight::Medium };
        let name = TextStyle::new(24, weight, TEXT);
        if selected {
            gfx.fill_round_rect(r, 14.0, SURFACE2);
            gfx.fill_round_rect(Rect::new(r.x, r.y + 12.0, 5.0, 36.0), 2.0, ACCENT);
            let x = NAME_X + gfx.measure(&split.name, name).min(NAME_W) + 24.0;
            let cy = r.y + ROW_H / 2.0;
            let ends = [
                (x, -1.0, Action::PrevTab, at > 0),
                (x + 28.0, 1.0, Action::NextTab, at + 1 < list.len()),
            ];
            for (cx, down, action, can) in ends {
                let (tip, base) = (cy + 7.0 * down, cy - 6.0 * down);
                let ink = if can { MUTED } else { LINE };
                gfx.fill_polygon(&[(cx, tip), (cx - 8.0, base), (cx + 8.0, base)], ink);
                self.arrows.push((Rect::new(cx - 14.0, r.y, 28.0, ROW_H), action));
            }
        } else {
            gfx.fill_round_rect(r, 14.0, SURFACE.alpha(0.6));
        }
        let number = TextStyle::new(20, Weight::SemiBold, DIM);
        gfx.text(M + 20.0, r.y + 38.0, &(at + 1).to_string(), number, Align::Centre);
        put(gfx, NAME_X, r.y + 39.0, &split.name, name, NAME_W);
        let time = TextStyle::new(20, Weight::Medium, MUTED);
        for (x, value) in [(PB_R, split.personal_best), (BEST_R, split.best_segment)] {
            gfx.text(x, r.y + 38.0, &time_or_dash(value), time, Align::Right);
        }
    }

    fn draw_notes(&self, gfx: &mut Gfx<'_>) {
        let style = TextStyle::new(13, Weight::Bold, MUTED);
        gfx.text(NOTES_X, HEAD_Y, "GOOD TO KNOW", style, Align::Left);
        let notes = [
            (
                "Finished Runs are kept.",
                "Editing Splits never discards a finished Run.",
            ),
            (
                "New Splits start empty.",
                "A new Split has no times until a Run records one.",
            ),
            ("Shared with LiveSplit.", "This Category is a LiveSplit file in"),
        ];
        let w = W - M - NOTES_X;
        let body = TextStyle::new(17, Weight::Medium, MUTED);
        let mut y = LIST_Y;
        for (head, line) in notes {
            gfx.fill_round_rect(Rect::new(NOTES_X, y, w, 116.0), 14.0, SURFACE.alpha(0.75));
            let style = TextStyle::new(20, Weight::Bold, TEXT);
            gfx.text(NOTES_X + 24.0, y + 44.0, head, style, Align::Left);
            gfx.text(NOTES_X + 24.0, y + 76.0, line, body, Align::Left);
            y += 132.0;
        }
        let path = TextStyle::new(15, Weight::Regular, MUTED);
        put(
            gfx,
            NOTES_X + 24.0,
            y - 132.0 + 102.0,
            &self.folder,
            path,
            w - 48.0,
        );
    }
}

/// Tells the player when a change wasn't made.
fn told(result: Result<(), Refused>) -> Transition {
    match result {
        Ok(()) => Transition::None,
        Err(refused) => Transition::Push(Box::new(refused.message())),
    }
}

impl Screen for SplitsEditor {
    fn title(&self) -> &str {
        "Edit splits"
    }

    fn takes_tabs(&self) -> bool {
        true
    }

    fn handle(&mut self, input: Input, ctx: &mut Ctx) -> Transition {
        if self.is_stale(ctx) {
            return Transition::Pop;
        }
        let (selected, len) = {
            let list = self.list.borrow();
            (list.selected, list.len())
        };
        match input {
            Input::Action(Action::Back) => return Transition::Pop,
            Input::Action(Action::Up) => self.list.borrow_mut().select(selected.saturating_sub(1)),
            Input::Action(Action::Down) => self.list.borrow_mut().select(selected + 1),
            Input::Action(Action::Confirm) => return self.choose(selected),
            Input::Action(Action::Sort) => {
                return Transition::Push(Box::new(self.add((selected + 1).min(len))));
            }
            Input::Action(Action::Options) => return self.remove_selected(),
            Input::Action(Action::PrevTab) => return self.move_selected(-1),
            Input::Action(Action::NextTab) => return self.move_selected(1),
            Input::Pointer(Pointer::Click { x, y }) => {
                if let Some(action) = hit(&self.arrows, x, y) {
                    return self.move_selected(if action == Action::PrevTab { -1 } else { 1 });
                }
                // The first click on a Split selects it, the next one renames it.
                match hit(&self.row_rects(), x, y) {
                    Some(at) if at == selected || at == len => {
                        self.list.borrow_mut().select(at);
                        return self.choose(at);
                    }
                    Some(at) => self.list.borrow_mut().select(at),
                    None => {}
                }
            }
            Input::Pointer(Pointer::Wheel { dy }) => {
                let by = -self.notches.turn(dy) as isize;
                let mut list = self.list.borrow_mut();
                list.top = list.top.saturating_add_signed(by).min(list.last_top());
            }
            _ => {}
        }
        Transition::None
    }

    fn tick(&mut self, ctx: &mut Ctx) -> Transition {
        if self.is_stale(ctx) {
            return Transition::Pop;
        }
        let mut list = self.list.borrow_mut();
        // A taller window shows more rows.
        list.top = list.top.min(list.last_top());
        let refused = list.refused.take();
        told(refused.map_or(Ok(()), Err))
    }

    fn draw(&mut self, gfx: &mut Gfx<'_>, ctx: &Ctx) {
        let (n, top, selected) = {
            let list = self.list.borrow();
            (list.len(), list.top.min(list.last_top()), list.selected)
        };
        let sub = format!("{}  ·  {}", self.game.title, count(n, "Split"));
        draw_head(gfx, ctx, &self.game, ["EDIT SPLITS", &self.name, &sub]);
        let rows = split_rows();
        heading(gfx, NAME_X, HEAD_Y, "SPLIT", MUTED, Shown { top, rows, n });
        let style = TextStyle::new(13, Weight::Bold, MUTED);
        gfx.text(PB_R, HEAD_Y, "PERSONAL BEST", style, Align::Right);
        gfx.text(BEST_R, HEAD_Y, "BEST SEGMENT", style, Align::Right);
        self.arrows.clear();
        for (r, at) in self.row_rects() {
            if at < n {
                self.draw_split(gfx, r, at);
                continue;
            }
            if selected == n {
                gfx.fill_round_rect(r, 14.0, SURFACE2);
                gfx.fill_round_rect(Rect::new(r.x, r.y + 12.0, 5.0, 36.0), 2.0, ACCENT);
            }
            gfx.stroke_round_rect_dashed(r, 14.0, 2.0, 10.0, 8.0, LINE);
            let ink = if selected == n { TEXT } else { MUTED };
            let style = TextStyle::new(22, Weight::SemiBold, ink);
            gfx.text(NAME_X, r.y + 39.0, "+  Add split", style, Align::Left);
        }
        self.draw_notes(gfx);
    }

    fn hints(&self) -> Vec<Hint> {
        let list = self.list.borrow();
        let back = Hint::new(&[Action::Back], "Back");
        if list.selected == list.len() {
            return vec![Hint::new(&[Action::Confirm], "Add split"), back];
        }
        // Moving up and down are two hints, as a click on a hint only does its first action.
        vec![
            Hint::new(&[Action::Confirm], "Rename"),
            back,
            Hint::new(&[Action::Sort], "Add split"),
            Hint::new(&[Action::Options], "Remove"),
            Hint::new(&[Action::PrevTab], "Move up"),
            Hint::new(&[Action::NextTab], "Move down"),
        ]
    }
}

/// What a typed name is for.
#[derive(Clone, Copy)]
enum Naming {
    Add,
    Rename,
}

/// The dialog that names a new Split or renames one, with the on-screen keyboard. It stays open with
/// what was typed when that can't be saved.
struct NameSplit {
    list: Rc<RefCell<List>>,
    to: Naming,
    at: usize,
    entry: TextEntry,
    /// The Category's name.
    category: String,
    /// The name an empty field stands for.
    fallback: String,
    note: String,
    kind: InputKind,
}

impl NameSplit {
    fn new(list: Rc<RefCell<List>>, to: Naming, at: usize, category: &str) -> NameSplit {
        let (name, note) = {
            let list = list.borrow();
            let splits = list.category.splits();
            match to {
                Naming::Rename => (splits[at].name.clone(), "Its times stay.".to_owned()),
                Naming::Add => {
                    let above = at.checked_sub(1).map(|above| splits[above].name.as_str());
                    let place = above.map_or(String::new(), |above| format!("It goes below “{above}”."));
                    (String::new(), place)
                }
            }
        };
        let fallback = match name.trim() {
            "" => format!("Split {}", at + 1),
            name => name.to_owned(),
        };
        NameSplit {
            list,
            to,
            at,
            entry: TextEntry::new(&name, MAX_NAME_CHARS),
            category: category.to_owned(),
            note: format!("Leave empty to use “{fallback}”. {note}"),
            fallback,
            kind: InputKind::Keyboard,
        }
    }

    fn save(&self) -> Transition {
        let typed = self.entry.text().trim();
        let name = if typed.is_empty() { &self.fallback } else { typed };
        let edit = match self.to {
            Naming::Add => Edit::Add(self.at, name.to_owned()),
            Naming::Rename => Edit::Rename(self.at, name.to_owned()),
        };
        match self.list.borrow_mut().edit(edit) {
            Ok(()) => Transition::Pop,
            Err(refused @ Refused::NotSaved(_)) => Transition::Push(Box::new(refused.message())),
            // Its place in the list may be another Split's now.
            Err(refused @ Refused::Changed) => Transition::Replace(Box::new(refused.message())),
        }
    }
}

impl Screen for NameSplit {
    fn title(&self) -> &str {
        match self.to {
            Naming::Add => "Add split",
            Naming::Rename => "Rename",
        }
    }

    fn is_modal(&self) -> bool {
        true
    }

    fn text_input(&self) -> bool {
        true
    }

    fn handle(&mut self, input: Input, _ctx: &mut Ctx) -> Transition {
        match self.entry.handle(input) {
            Outcome::Submit => self.save(),
            Outcome::Cancel => Transition::Pop,
            Outcome::None | Outcome::Changed => Transition::None,
        }
    }

    fn draw(&mut self, gfx: &mut Gfx<'_>, ctx: &Ctx) {
        self.kind = ctx.input_kind;
        super::message::dim(gfx);
        let heading = match self.to {
            Naming::Add => "Add split",
            Naming::Rename => "Rename",
        };
        draw_name_panel(
            gfx,
            &mut self.entry,
            heading,
            &self.category,
            &self.fallback,
            &self.note,
            MAX_NAME_CHARS,
        );
    }

    fn hints(&self) -> Vec<Hint> {
        TextEntry::hints(self.kind, "Save")
    }
}

#[cfg(test)]
#[path = "splits_editor_tests.rs"]
mod tests;
