//! A Game's Speedrun Page (FR-RUN-1, FR-RUN-8): its Categories, and the Splits and Run history of
//! the selected one, after `screen_speedrun_page` in `design/generate_mockups.py`.
//!
//! The Categories are the `.lss` files in the Game's splits folder. While the page is open it
//! compares the folder with what it last read once every [`CHECK_MS`] and reads it again when
//! something changed (FR-RUN-3). The Games Root watcher doesn't watch `splits/`: it would cost a
//! recursive watch over every Game's Categories, for the one folder shown here.

use std::cell::RefCell;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use super::confirm::Confirm;
use super::details::date_label;
use super::message::Message;
use super::options::draw_name_panel;
use super::splits_editor::SplitsEditor;
use crate::cores;
use crate::ctx::{Ctx, Play, Start};
use crate::launch;
use crate::library::db::GameRow;
use crate::session::sdl::local_time;
use crate::speedrun::files::{self, Listed};
use crate::speedrun::{Category, CategoryError, TimeSpan};
use crate::systems::{self, System};
use crate::ui::cover::{self, ellipsize};
use crate::ui::gfx::{Align, Gfx, TextStyle};
use crate::ui::input::{Action, Input, InputKind, Pointer, glyph_label};
use crate::ui::nav::{Hint, Screen, Transition};
use crate::ui::scroll::Notches;
use crate::ui::text::Weight;
use crate::ui::text_entry::{Outcome, TextEntry};
use crate::ui::theme::{ACCENT, Colour, DIM, LINE, MUTED, SURFACE, SURFACE2, TEXT, WARN};
use crate::ui::{M, Rect, W, chrome, hit};

/// How often the open page looks for changes in the folder.
const CHECK_MS: u64 = 1000;
/// The one Split a new Category starts with, at its end: a timer needs at least one.
const FIRST_SPLIT: &str = "Finish";
/// The name a new Category gets when none is typed.
const DEFAULT_NAME: &str = "Any%";
const MAX_NAME_CHARS: usize = 60;

const COVER: Rect = Rect::new(M, 136.0, 92.0, 138.0);
const HEAD_X: f32 = M + 124.0;
const BUTTON_Y: f32 = 304.0;
const BUTTON_H: f32 = 64.0;
const BUTTON_GAP: f32 = 16.0;
const LIST_Y: f32 = 448.0;
const LIST_PITCH: f32 = 108.0;
const PANEL_X: f32 = M + 560.0;
const PANEL_Y: f32 = 400.0;
const PANEL_W: f32 = W - 2.0 * M - 560.0;
/// The first row of the Splits and of the Run history, and the space from one to the next.
const ROW_Y: f32 = PANEL_Y + 118.0;
const ROW_PITCH: f32 = 46.0;
const SPLITS_X: f32 = PANEL_X + 32.0;
/// Right edges of the Personal Best and Best Segment columns.
const PB_R: f32 = PANEL_X + 520.0;
const BEST_R: f32 = PANEL_X + 712.0;
const HISTORY_X: f32 = PANEL_X + 768.0;
const HISTORY_R: f32 = PANEL_X + PANEL_W - 32.0;

const WHITE: Colour = Colour::hex(0xFFFFFF);

fn panel() -> Rect {
    Rect::new(PANEL_X, PANEL_Y, PANEL_W, chrome::hintbar_top() - 20.0 - PANEL_Y)
}

/// How many Categories, Splits and finished Runs fit at once.
fn list_rows() -> usize {
    ((chrome::hintbar_top() - LIST_Y) / LIST_PITCH) as usize
}

fn split_rows() -> usize {
    ((panel().h - 118.0 - 104.0) / ROW_PITCH) as usize
}

fn history_rows() -> usize {
    ((panel().h - 118.0 - 58.0) / ROW_PITCH) as usize
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Button {
    Start,
    EditSplits,
    New,
    Rename,
    Delete,
}

impl Button {
    fn label(self) -> &'static str {
        match self {
            Button::Start => "Start run",
            Button::EditSplits => "Edit splits",
            Button::New => "New category",
            Button::Rename => "Rename",
            Button::Delete => "Delete",
        }
    }

    fn width(self) -> f32 {
        match self {
            Button::Start => 176.0,
            Button::EditSplits => 212.0,
            Button::New => 250.0,
            Button::Rename => 146.0,
            Button::Delete => 134.0,
        }
    }

    /// The controller button or key that presses it from anywhere on the page.
    fn shortcut(self) -> Option<Action> {
        match self {
            Button::EditSplits => Some(Action::Sort),
            Button::New => Some(Action::Options),
            Button::Start | Button::Rename | Button::Delete => None,
        }
    }
}

/// What has the focus. The Splits and the history only take it when they are too long to show whole,
/// to scroll them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Focus {
    Button(Button),
    List,
    Splits,
    History,
}

/// What the panel shows of a Category, worked out once when its file is read.
#[derive(Debug)]
struct Detail {
    personal_best: Option<TimeSpan>,
    attempts: u32,
    splits: Vec<SplitLine>,
    sum_of_best: Option<TimeSpan>,
    history: Vec<HistoryLine>,
}

#[derive(Debug)]
struct SplitLine {
    name: String,
    personal_best: Option<TimeSpan>,
    best_segment: Option<TimeSpan>,
}

#[derive(Debug, PartialEq)]
struct HistoryLine {
    date: String,
    time: TimeSpan,
    personal_best: bool,
}

impl Detail {
    fn new(category: &Category) -> Detail {
        let splits = category.splits().iter().map(|split| SplitLine {
            name: split.name.clone(),
            personal_best: split.personal_best,
            best_segment: split.best_segment,
        });
        let history = category.finished_runs().into_iter().map(|run| HistoryLine {
            date: run
                .date
                .and_then(day)
                .unwrap_or_else(|| "Unknown date".to_owned()),
            time: run.time,
            personal_best: run.personal_best,
        });
        Detail {
            personal_best: category.personal_best(),
            attempts: category.attempt_count(),
            splits: splits.collect(),
            sum_of_best: category.sum_of_best(),
            history: history.collect(),
        }
    }

    fn summary(&self) -> String {
        let attempts = count(self.attempts as usize, "attempt");
        match self.personal_best {
            Some(time) => format!("Personal Best {time}  ·  {attempts}"),
            None => format!("No Personal Best yet  ·  {attempts}"),
        }
    }
}

/// The local day of `time`, as "3 Oct 2026".
fn day(time: SystemTime) -> Option<String> {
    let since = time.duration_since(UNIX_EPOCH).ok()?;
    local_time(i64::try_from(since.as_nanos()).ok()?).map(date_label)
}

pub(super) fn count(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

pub(super) fn time_or_dash(time: Option<TimeSpan>) -> String {
    time.map_or_else(|| "—".to_owned(), |time| time.to_string())
}

/// One `.lss` file: a Category, or why it can't be read.
struct Entry {
    path: PathBuf,
    name: String,
    detail: Result<Detail, String>,
}

impl Entry {
    fn new(listed: Listed) -> Entry {
        Entry {
            name: listed.name(),
            detail: listed
                .category
                .as_ref()
                .map(Detail::new)
                .map_err(ToString::to_string),
            path: listed.path,
        }
    }
}

/// The `.lss` files in the folder with their sizes and times of change, to notice changes by.
type Stamp = Vec<(PathBuf, u64, Option<SystemTime>)>;

fn stamp(folder: &Path) -> Stamp {
    let mut stamp: Stamp = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e.eq_ignore_ascii_case("lss")))
        .map(|path| match fs::metadata(&path) {
            Ok(meta) => (path, meta.len(), meta.modified().ok()),
            // A link to nothing, until its drive is there.
            Err(_) => (path, 0, None),
        })
        .collect();
    stamp.sort();
    stamp
}

/// The folder with `game`'s Categories, under the Games Root as it is now.
pub(super) fn game_folder(game: &GameRow, ctx: &Ctx) -> PathBuf {
    files::folder(&ctx.games_root, &game.system, Path::new(&game.rel_path))
}

/// What a dialog over the page did, left for the page to follow.
pub(super) struct Done {
    /// The Category to select, if it is still there.
    pub path: PathBuf,
    pub error: Option<String>,
}

pub(super) type Outbox = Rc<RefCell<Option<Done>>>;

pub struct SpeedrunPage {
    game: GameRow,
    system: Option<&'static System>,
    revision: u64,
    /// The Game was hidden or left its folder: the page pops.
    gone: bool,
    folder: PathBuf,
    entries: Vec<Entry>,
    /// Why the folder can't be read.
    problem: Option<String>,
    stamp: Stamp,
    checked: u64,
    done: Outbox,
    selected: usize,
    focus: Focus,
    /// The first row shown of the Categories, the Splits and the history.
    list_top: usize,
    splits_top: usize,
    history_top: usize,
    pointer: (f32, f32),
    notches: Notches,
}

impl SpeedrunPage {
    pub fn new(game: GameRow, ctx: &Ctx) -> SpeedrunPage {
        let mut page = SpeedrunPage {
            system: systems::by_id(&game.system),
            folder: game_folder(&game, ctx),
            game,
            revision: ctx.revision,
            gone: false,
            entries: Vec::new(),
            problem: None,
            stamp: Vec::new(),
            checked: ctx.ticks,
            done: Outbox::default(),
            selected: 0,
            focus: Focus::List,
            list_top: 0,
            splits_top: 0,
            history_top: 0,
            pointer: (0.0, 0.0),
            notches: Notches::default(),
        };
        page.read(None);
        page
    }

    /// Reads the folder and selects the Category at `select`, or the one that was selected.
    fn read(&mut self, select: Option<PathBuf>) {
        let before = self.current().map(|entry| entry.path.clone());
        // Taken first, so a change while reading is noticed at the next check.
        self.stamp = stamp(&self.folder);
        match files::list(&self.folder) {
            Ok(listed) => {
                self.entries = listed.into_iter().map(Entry::new).collect();
                self.problem = None;
            }
            Err(e) => {
                self.entries.clear();
                self.problem = Some(e.to_string());
            }
        }
        let find = |path: &PathBuf| self.entries.iter().position(|entry| entry.path == *path);
        let found = select.as_ref().and_then(find).or(before.as_ref().and_then(find));
        let at = found.unwrap_or(self.selected.min(self.entries.len().saturating_sub(1)));
        let same = self.entries.get(at).map(|entry| &entry.path) == before.as_ref();
        self.selected = at;
        if !same {
            (self.splits_top, self.history_top) = (0, 0);
        }
        self.show_selected();
        self.settle();
    }

    /// Keeps the scrolled rows and the focus on something that is there, also once a taller window
    /// shows more rows.
    fn settle(&mut self) {
        let (splits, history) = self.overflow();
        self.list_top = self.list_top.min(self.entries.len().saturating_sub(list_rows()));
        self.splits_top = self.splits_top.min(splits);
        self.history_top = self.history_top.min(history);
        let there = match self.focus {
            Focus::Button(button) => self.buttons().contains(&button),
            Focus::List => !self.entries.is_empty(),
            Focus::Splits => splits > 0,
            Focus::History => history > 0,
        };
        if !there {
            self.focus = if self.entries.is_empty() {
                Focus::Button(Button::New)
            } else {
                Focus::List
            };
        }
    }

    /// Follows the library, what a dialog did, and the folder. Returns a message to show.
    fn sync(&mut self, ctx: &Ctx) -> Option<Message> {
        self.settle();
        if self.revision != ctx.revision {
            self.revision = ctx.revision;
            match ctx.library.game(self.game.id) {
                Ok(Some(game)) => self.game = game,
                Ok(None) => self.gone = true,
                Err(e) => eprintln!("panthalassa: {e}"),
            }
            // Settings can move the Games Root while the page is open.
            let folder = game_folder(&self.game, ctx);
            if folder != self.folder {
                self.folder = folder;
                self.read(None);
            }
        }
        let done = self.done.borrow_mut().take();
        if let Some(done) = done {
            self.read(Some(done.path));
            return done.error.map(|e| Message::new("That didn't work", e));
        }
        if ctx.ticks.saturating_sub(self.checked) >= CHECK_MS {
            self.checked = ctx.ticks;
            if stamp(&self.folder) != self.stamp {
                self.read(None);
            }
        }
        None
    }

    fn current(&self) -> Option<&Entry> {
        self.entries.get(self.selected)
    }

    fn detail(&self) -> Option<&Detail> {
        self.current()?.detail.as_ref().ok()
    }

    /// The buttons for the selected Category, in order. One whose file can't be read can only be deleted.
    fn buttons(&self) -> Vec<Button> {
        let mut buttons = Vec::new();
        if self.can_run() {
            buttons.push(Button::Start);
        }
        if self.detail().is_some() {
            buttons.push(Button::EditSplits);
        }
        buttons.push(Button::New);
        if self.detail().is_some() {
            buttons.push(Button::Rename);
        }
        if self.current().is_some() {
            buttons.push(Button::Delete);
        }
        buttons
    }

    fn button_rects(&self) -> Vec<(Rect, Button)> {
        let mut x = M;
        let place = |button: Button| {
            let r = Rect::new(x, BUTTON_Y, button.width(), BUTTON_H);
            x += r.w + BUTTON_GAP;
            (r, button)
        };
        self.buttons().into_iter().map(place).collect()
    }

    fn list_rects(&self) -> Vec<(Rect, usize)> {
        let shown = self.list_top..self.entries.len().min(self.list_top + list_rows());
        let rect = |i: usize| {
            let y = LIST_Y + (i - self.list_top) as f32 * LIST_PITCH;
            (Rect::new(M - 24.0, y, 544.0, 96.0), i)
        };
        shown.map(rect).collect()
    }

    /// Whether the selected Category can be run: its file is readable and the Game runs in
    /// Panthalassa's own window.
    fn can_run(&self) -> bool {
        let embedded = self
            .system
            .is_some_and(|system| cores::for_system(system).is_some());
        embedded && self.detail().is_some()
    }

    fn start_run(&self, ctx: &mut Ctx) -> Transition {
        let Some(entry) = self.current().filter(|_| self.can_run()) else {
            return Transition::None;
        };
        let play = Play {
            game: self.game.clone(),
            start: Start::PowerOn,
            run: Some(entry.path.clone()),
        };
        launch::confirm_play(play, ctx)
    }

    fn press(&self, button: Button, ctx: &mut Ctx) -> Transition {
        match button {
            Button::Start => self.start_run(ctx),
            Button::EditSplits => self.edit_splits(),
            Button::New => Transition::Push(Box::new(self.new_category(ctx))),
            Button::Rename => push(self.rename(ctx)),
            Button::Delete => push(self.delete()),
        }
    }

    fn edit_splits(&self) -> Transition {
        let Some(entry) = self.current() else {
            return Transition::None;
        };
        let (path, done) = (entry.path.clone(), self.done.clone());
        match SplitsEditor::open(self.game.clone(), entry.name.clone(), path, done) {
            Ok(editor) => Transition::Push(Box::new(editor)),
            Err(e) => {
                let body = format!("The Category can't be read: {e}");
                Transition::Push(Box::new(Message::new("That didn't work", body)))
            }
        }
    }

    fn new_category(&self, ctx: &Ctx) -> NameCategory {
        let to = Naming::New {
            folder: self.folder.clone(),
            game: self.game.title.clone(),
        };
        NameCategory::new(to, "", &self.game.title, self.done.clone(), ctx.input_kind)
    }

    fn rename(&self, ctx: &Ctx) -> Option<NameCategory> {
        let entry = self.current().filter(|entry| entry.detail.is_ok())?;
        let to = Naming::Rename(entry.path.clone());
        Some(NameCategory::new(
            to,
            &entry.name,
            &self.game.title,
            self.done.clone(),
            ctx.input_kind,
        ))
    }

    fn delete(&self) -> Option<Confirm> {
        let entry = self.current()?;
        let body = match &entry.detail {
            Ok(_) => "Its Splits, times and Run history are deleted for good.",
            Err(_) => "The file is deleted for good.",
        };
        let (path, done) = (entry.path.clone(), self.done.clone());
        let title = format!("Delete “{}”?", entry.name);
        Some(Confirm::hold(
            title,
            body,
            "Delete",
            "Hold to delete",
            move |_| {
                let error = match files::delete(&path) {
                    Err(e) if e.kind() != io::ErrorKind::NotFound => {
                        Some(format!("It can't be deleted: {e}"))
                    }
                    _ => None,
                };
                *done.borrow_mut() = Some(Done { path, error });
            },
        ))
    }

    fn select(&mut self, at: usize) {
        if at != self.selected {
            self.selected = at;
            (self.splits_top, self.history_top) = (0, 0);
        }
        self.show_selected();
    }

    fn show_selected(&mut self) {
        let last = self.entries.len().saturating_sub(list_rows());
        let first = (self.selected + 1).saturating_sub(list_rows());
        self.list_top = self.list_top.clamp(first, self.selected.max(first)).min(last);
    }

    /// How far the Splits and the history scroll.
    fn overflow(&self) -> (usize, usize) {
        self.detail().map_or((0, 0), |detail| {
            (
                detail.splits.len().saturating_sub(split_rows()),
                detail.history.len().saturating_sub(history_rows()),
            )
        })
    }

    fn scroll(&mut self, what: Focus, by: isize) {
        let (splits, history) = self.overflow();
        let (top, last) = match what {
            Focus::Splits => (&mut self.splits_top, splits),
            Focus::History => (&mut self.history_top, history),
            _ => (&mut self.list_top, self.entries.len().saturating_sub(list_rows())),
        };
        *top = top.saturating_add_signed(by).min(last);
    }

    fn move_focus(&mut self, dir: Action) {
        let (splits, history) = self.overflow();
        match (self.focus, dir) {
            (Focus::Button(_), Action::Down) if !self.entries.is_empty() => self.focus = Focus::List,
            (Focus::Button(button), Action::Left | Action::Right) => {
                let buttons = self.buttons();
                let at = buttons.iter().position(|&b| b == button).unwrap_or(0);
                let to = if dir == Action::Left {
                    at.saturating_sub(1)
                } else {
                    at + 1
                };
                self.focus = Focus::Button(buttons[to.min(buttons.len() - 1)]);
            }
            (Focus::List, Action::Up) if self.selected == 0 => self.focus = Focus::Button(self.buttons()[0]),
            (Focus::List, Action::Up) => self.select(self.selected - 1),
            (Focus::List, Action::Down) => self.select((self.selected + 1).min(self.entries.len() - 1)),
            (Focus::List, Action::Right) if splits > 0 => self.focus = Focus::Splits,
            (Focus::List | Focus::Splits, Action::Right) if history > 0 => self.focus = Focus::History,
            (Focus::History, Action::Left) if splits > 0 => self.focus = Focus::Splits,
            (Focus::Splits | Focus::History, Action::Left) => self.focus = Focus::List,
            (Focus::Splits | Focus::History, Action::Up) => self.scroll(self.focus, -1),
            (Focus::Splits | Focus::History, Action::Down) => self.scroll(self.focus, 1),
            _ => {}
        }
    }

    fn draw_buttons(&self, gfx: &mut Gfx<'_>, ctx: &Ctx) {
        for (r, button) in self.button_rects() {
            gfx.fill_round_rect(r, 32.0, SURFACE.alpha(0.85));
            gfx.stroke_round_rect(r, 32.0, 2.0, LINE);
            let style = TextStyle::new(22, Weight::Bold, TEXT);
            let (cy, mut x) = (r.y + r.h / 2.0, r.x + 28.0);
            if let Some(action) = button.shortcut() {
                let label = glyph_label(action, ctx.input_kind, ctx.button_style);
                x += chrome::glyph(gfx, x, cy, label) + 14.0;
                gfx.text(x, cy + 8.0, button.label(), style, Align::Left);
            } else {
                gfx.text(r.x + r.w / 2.0, cy + 8.0, button.label(), style, Align::Centre);
            }
            if self.focus == Focus::Button(button) {
                gfx.stroke_round_rect(r.inset(-5.0), 37.0, 3.0, WHITE);
            }
        }
    }

    fn draw_list(&self, gfx: &mut Gfx<'_>) {
        let n = self.entries.len();
        heading(
            gfx,
            M,
            428.0,
            "CATEGORIES",
            MUTED,
            Shown {
                top: self.list_top,
                rows: list_rows(),
                n,
            },
        );
        for (r, i) in self.list_rects() {
            let entry = &self.entries[i];
            let selected = i == self.selected;
            if selected {
                gfx.fill_round_rect(r, 14.0, SURFACE2);
                if self.focus == Focus::List {
                    gfx.fill_round_rect(Rect::new(r.x, r.y + 22.0, 5.0, 52.0), 2.0, ACCENT);
                }
                let style = TextStyle::new(26, Weight::SemiBold, MUTED);
                gfx.text(M + 496.0, r.y + 58.0, "›", style, Align::Right);
            }
            let weight = if selected { Weight::Bold } else { Weight::SemiBold };
            put(
                gfx,
                M,
                r.y + 44.0,
                &entry.name,
                TextStyle::new(26, weight, TEXT),
                460.0,
            );
            let (line, ink) = match &entry.detail {
                Ok(detail) => (detail.summary(), MUTED),
                Err(_) => ("This file can't be read".to_owned(), WARN),
            };
            put(
                gfx,
                M,
                r.y + 76.0,
                &line,
                TextStyle::new(18, Weight::Medium, ink),
                460.0,
            );
        }
    }

    fn draw_panel(&self, gfx: &mut Gfx<'_>) {
        let p = panel();
        gfx.fill_round_rect(p, 18.0, SURFACE.alpha(0.75));
        let title = TextStyle::new(30, Weight::ExtraBold, TEXT);
        let small = TextStyle::new(18, Weight::Medium, MUTED);
        let Some(entry) = self.current() else {
            let (head, line) = match &self.problem {
                Some(e) => ("The splits folder can't be read", e.clone()),
                None => (
                    "No Categories yet",
                    "Make one with New category, or put a LiveSplit .lss file in this folder:".to_owned(),
                ),
            };
            put(gfx, SPLITS_X, p.y + 56.0, head, title, p.w - 64.0);
            put(gfx, SPLITS_X, p.y + 100.0, &line, small, p.w - 64.0);
            let folder = super::home::tilde(&self.folder, dirs::home_dir().as_deref());
            let style = TextStyle::new(18, Weight::Regular, TEXT);
            put(gfx, SPLITS_X, p.y + 134.0, &folder, style, p.w - 64.0);
            return;
        };
        let detail = match &entry.detail {
            Ok(detail) => detail,
            Err(problem) => {
                put(gfx, SPLITS_X, p.y + 56.0, &entry.name, title, p.w - 64.0);
                let style = TextStyle::new(20, Weight::Medium, WARN);
                let mut y = p.y + 104.0;
                for line in gfx.wrap(&format!("This file can't be read: {problem}"), style, p.w - 64.0) {
                    put(gfx, SPLITS_X, y, &line, style, p.w - 64.0);
                    y += 30.0;
                }
                let file = entry.path.file_name().unwrap_or_default().to_string_lossy();
                put(gfx, SPLITS_X, y + 10.0, &file, small, p.w - 64.0);
                return;
            }
        };
        let runs = count(detail.history.len(), "finished Run");
        let totals = format!("{}  ·  {runs}", count(detail.attempts as usize, "attempt"));
        gfx.text(HISTORY_R, p.y + 56.0, &totals, small, Align::Right);
        let room = p.w - 64.0 - gfx.measure(&totals, small) - 32.0;
        put(gfx, SPLITS_X, p.y + 56.0, &entry.name, title, room);
        self.draw_splits(gfx, detail);
        gfx.fill_rect(Rect::new(HISTORY_X - 28.0, p.y + 84.0, 1.0, p.h - 116.0), LINE);
        self.draw_history(gfx, detail);
    }

    fn draw_splits(&self, gfx: &mut Gfx<'_>, detail: &Detail) {
        let y = PANEL_Y + 104.0;
        let ink = if self.focus == Focus::Splits { TEXT } else { MUTED };
        let (top, rows, n) = (self.splits_top, split_rows(), detail.splits.len());
        heading(gfx, SPLITS_X, y, "SPLIT", ink, Shown { top, rows, n });
        let head = TextStyle::new(13, Weight::Bold, MUTED);
        gfx.text(PB_R, y, "PERSONAL BEST", head, Align::Right);
        gfx.text(BEST_R, y, "BEST SEGMENT", head, Align::Right);
        let mut y = ROW_Y;
        for (i, split) in detail.splits.iter().enumerate().skip(top).take(rows) {
            gfx.fill_rect(Rect::new(SPLITS_X, y, BEST_R - SPLITS_X, 1.0), LINE);
            let base = y + 31.0;
            let number = TextStyle::new(18, Weight::Medium, DIM);
            gfx.text(SPLITS_X, base, &(i + 1).to_string(), number, Align::Left);
            let name = TextStyle::new(20, Weight::Medium, TEXT);
            put(gfx, SPLITS_X + 34.0, base, &split.name, name, 330.0);
            let time = TextStyle::new(20, Weight::SemiBold, TEXT);
            gfx.text(PB_R, base, &time_or_dash(split.personal_best), time, Align::Right);
            let best = TextStyle::new(20, Weight::Medium, MUTED);
            gfx.text(
                BEST_R,
                base,
                &time_or_dash(split.best_segment),
                best,
                Align::Right,
            );
            y += ROW_PITCH;
        }
        gfx.fill_rect(Rect::new(SPLITS_X, y, BEST_R - SPLITS_X, 2.0), LINE);
        let sum = TextStyle::new(20, Weight::Bold, TEXT);
        gfx.text(SPLITS_X, y + 40.0, "Sum of Best", sum, Align::Left);
        gfx.text(
            BEST_R,
            y + 40.0,
            &time_or_dash(detail.sum_of_best),
            sum,
            Align::Right,
        );
    }

    fn draw_history(&self, gfx: &mut Gfx<'_>, detail: &Detail) {
        let ink = if self.focus == Focus::History { TEXT } else { MUTED };
        let (top, rows, n) = (self.history_top, history_rows(), detail.history.len());
        heading(
            gfx,
            HISTORY_X,
            PANEL_Y + 104.0,
            "RUN HISTORY",
            ink,
            Shown { top, rows, n },
        );
        if n == 0 {
            let style = TextStyle::new(18, Weight::Medium, MUTED);
            gfx.text(
                HISTORY_X,
                ROW_Y + 31.0,
                "No finished Runs yet",
                style,
                Align::Left,
            );
        }
        let mut y = ROW_Y;
        for run in detail.history.iter().skip(top).take(rows) {
            let (ink, weight) = if run.personal_best {
                let r = Rect::new(HISTORY_X - 12.0, y + 2.0, HISTORY_R - HISTORY_X + 24.0, 42.0);
                gfx.fill_round_rect(r, 10.0, ACCENT.alpha(0.16));
                gfx.fill_round_rect(Rect::new(HISTORY_X + 124.0, y + 12.0, 112.0, 22.0), 11.0, ACCENT);
                let badge = TextStyle::new(11, Weight::ExtraBold, TEXT);
                gfx.text(HISTORY_X + 180.0, y + 27.0, "PERSONAL BEST", badge, Align::Centre);
                (TEXT, Weight::Bold)
            } else {
                (MUTED, Weight::SemiBold)
            };
            let date = TextStyle::new(18, Weight::Medium, ink);
            gfx.text(HISTORY_X, y + 31.0, &run.date, date, Align::Left);
            let time = TextStyle::new(20, weight, TEXT);
            gfx.text(HISTORY_R, y + 31.0, &run.time.to_string(), time, Align::Right);
            y += ROW_PITCH;
        }
    }
}

fn push(screen: Option<impl Screen + 'static>) -> Transition {
    screen.map_or(Transition::None, |screen| Transition::Push(Box::new(screen)))
}

/// Text cut to `w` with an ellipsis.
pub(super) fn put(gfx: &mut Gfx<'_>, x: f32, y: f32, text: &str, style: TextStyle, w: f32) {
    let text = ellipsize(text, w, |s| gfx.measure(s, style));
    gfx.text(x, y, &text, style, Align::Left);
}

/// The background and the head of the page, also of the Splits editor: the Game's cover, with an
/// eyebrow, a title and a line under it.
pub(super) fn draw_head(gfx: &mut Gfx<'_>, ctx: &Ctx, game: &GameRow, [eyebrow, title, sub]: [&str; 3]) {
    let colour = systems::by_id(&game.system).map_or(0x5B6477, |s| s.colour);
    chrome::background_tinted(gfx, Colour::hex(colour), 0.35);
    let art = ctx.artwork.cover(&ctx.library, game);
    cover::draw(gfx, COVER, game, &art, false, false);
    let style = TextStyle::new(15, Weight::Bold, ACCENT);
    gfx.text(HEAD_X, 168.0, eyebrow, style, Align::Left);
    let style = TextStyle::new(48, Weight::ExtraBold, TEXT);
    put(gfx, HEAD_X - 2.0, 224.0, title, style, W - M - HEAD_X);
    let style = TextStyle::new(20, Weight::Medium, MUTED);
    put(gfx, HEAD_X, 260.0, sub, style, W - M - HEAD_X);
}

/// The rows of a column that show: `rows` from `top` on, of `n`.
pub(super) struct Shown {
    pub top: usize,
    pub rows: usize,
    pub n: usize,
}

/// A column's heading, with which rows show when they don't all fit.
pub(super) fn heading(gfx: &mut Gfx<'_>, x: f32, y: f32, label: &str, ink: Colour, shown: Shown) {
    let Shown { top, rows, n } = shown;
    let style = TextStyle::new(13, Weight::Bold, ink);
    let w = gfx.text(x, y, label, style, Align::Left);
    if n > rows {
        let shown = format!("{}–{} of {n}", top + 1, (top + rows).min(n));
        gfx.text(x + w + 12.0, y, &shown, style, Align::Left);
    }
}

impl Screen for SpeedrunPage {
    fn title(&self) -> &str {
        "Speedrun"
    }

    fn handle(&mut self, input: Input, ctx: &mut Ctx) -> Transition {
        if let Some(message) = self.sync(ctx) {
            return Transition::Push(Box::new(message));
        }
        if self.gone {
            return Transition::Pop;
        }
        match input {
            Input::Action(Action::Back) => return Transition::Pop,
            Input::Action(Action::Confirm) => {
                return match self.focus {
                    Focus::Button(button) => self.press(button, ctx),
                    Focus::List => self.start_run(ctx),
                    _ => Transition::None,
                };
            }
            Input::Action(dir @ (Action::Up | Action::Down | Action::Left | Action::Right)) => {
                self.move_focus(dir);
            }
            Input::Action(action) => {
                let buttons = self.buttons();
                if let Some(&button) = buttons.iter().find(|b| b.shortcut() == Some(action)) {
                    return self.press(button, ctx);
                }
            }
            Input::Pointer(Pointer::Move { x, y }) => {
                self.pointer = (x, y);
                if let Some(button) = hit(&self.button_rects(), x, y) {
                    self.focus = Focus::Button(button);
                }
            }
            Input::Pointer(Pointer::Click { x, y }) => {
                if let Some(button) = hit(&self.button_rects(), x, y) {
                    self.focus = Focus::Button(button);
                    return self.press(button, ctx);
                }
                if let Some(at) = hit(&self.list_rects(), x, y) {
                    self.focus = Focus::List;
                    self.select(at);
                }
            }
            Input::Pointer(Pointer::Wheel { dy }) => {
                let by = -self.notches.turn(dy) as isize;
                let what = match self.pointer.0 {
                    x if x < PANEL_X => Focus::List,
                    x if x < HISTORY_X - 28.0 => Focus::Splits,
                    _ => Focus::History,
                };
                self.scroll(what, by);
            }
            _ => {}
        }
        Transition::None
    }

    fn tick(&mut self, ctx: &mut Ctx) -> Transition {
        match self.sync(ctx) {
            Some(message) => Transition::Push(Box::new(message)),
            None if self.gone => Transition::Pop,
            None => Transition::None,
        }
    }

    fn draw(&mut self, gfx: &mut Gfx<'_>, ctx: &Ctx) {
        let system = self.system.map_or("?", |s| s.short);
        let categories = match self.entries.len() {
            1 => "1 Category".to_owned(),
            n => format!("{n} Categories"),
        };
        let line = format!("{system}  ·  {categories}");
        draw_head(gfx, ctx, &self.game, ["SPEEDRUN", &self.game.title, &line]);
        self.draw_buttons(gfx, ctx);
        self.draw_list(gfx);
        self.draw_panel(gfx);
    }

    fn hints(&self) -> Vec<Hint> {
        let mut hints = Vec::new();
        if let Focus::Button(button) = self.focus {
            hints.push(Hint::new(&[Action::Confirm], button.label()));
        } else if self.focus == Focus::List && self.can_run() {
            hints.push(Hint::new(&[Action::Confirm], Button::Start.label()));
        }
        hints.push(Hint::new(&[Action::Back], "Back"));
        if self.detail().is_some() {
            hints.push(Hint::new(&[Action::Sort], Button::EditSplits.label()));
        }
        hints.push(Hint::new(&[Action::Options], Button::New.label()));
        hints
    }
}

/// What a typed name is for.
enum Naming {
    New { folder: PathBuf, game: String },
    Rename(PathBuf),
}

/// The dialog that names a new Category or renames one, with the on-screen keyboard.
struct NameCategory {
    to: Naming,
    entry: TextEntry,
    game: String,
    /// The name an empty field stands for.
    fallback: String,
    done: Outbox,
    kind: InputKind,
}

impl NameCategory {
    fn new(to: Naming, name: &str, game: &str, done: Outbox, kind: InputKind) -> NameCategory {
        NameCategory {
            fallback: if name.is_empty() { DEFAULT_NAME } else { name }.to_owned(),
            to,
            entry: TextEntry::new(name, MAX_NAME_CHARS),
            game: game.to_owned(),
            done,
            kind,
        }
    }

    fn save(&self) -> Result<PathBuf, CategoryError> {
        let typed = self.entry.text().trim();
        let name = if typed.is_empty() { &self.fallback } else { typed };
        match &self.to {
            Naming::New { folder, game } => files::create(folder, game, name, &[FIRST_SPLIT]),
            Naming::Rename(path) => {
                // Read again, so a change LiveSplit made meanwhile is kept.
                let mut category = files::load(path)?;
                category.rename(name);
                files::save(path, &category)?;
                Ok(path.clone())
            }
        }
    }
}

impl Screen for NameCategory {
    fn title(&self) -> &str {
        match self.to {
            Naming::New { .. } => "New category",
            Naming::Rename(_) => "Rename",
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
            Outcome::Submit => {
                let done = match self.save() {
                    Ok(path) => Done { path, error: None },
                    Err(e) => Done {
                        path: PathBuf::new(),
                        error: Some(format!("The Category can't be saved: {e}")),
                    },
                };
                *self.done.borrow_mut() = Some(done);
                Transition::Pop
            }
            Outcome::Cancel => Transition::Pop,
            Outcome::None | Outcome::Changed => Transition::None,
        }
    }

    fn draw(&mut self, gfx: &mut Gfx<'_>, ctx: &Ctx) {
        self.kind = ctx.input_kind;
        super::message::dim(gfx);
        let (heading, note) = match self.to {
            Naming::New { .. } => (
                "New category",
                format!(
                    "Leave empty to use “{}”. It starts with one Split.",
                    self.fallback
                ),
            ),
            Naming::Rename(_) => (
                "Rename",
                format!(
                    "Leave empty to keep “{}”. The file keeps its name.",
                    self.fallback
                ),
            ),
        };
        let entry = &mut self.entry;
        draw_name_panel(
            gfx,
            entry,
            heading,
            &self.game,
            &self.fallback,
            &note,
            MAX_NAME_CHARS,
        );
    }

    fn hints(&self) -> Vec<Hint> {
        TextEntry::hints(self.kind, "Save")
    }
}

#[cfg(test)]
#[path = "speedrun_tests.rs"]
mod tests;
