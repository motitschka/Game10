//! The Search screen (US-21, FR-SRCH-1–3): a field, and the visible Games whose Display Title matches
//! it as a grid of covers with their Systems' tags, beside the shark with the chosen one on its
//! handheld, after `design/panthalassa/32-checker-bay-screens.js`.

use super::behind::{self, Shown};
use super::details::DetailsPage;
use super::game_grid::{draw_cover, is_page_key, page, refocus, rows_shown, step};
use super::options::OptionsMenu;
use crate::ctx::Ctx;
use crate::library::db::GameRow;
use crate::ui::bay::Palette;
use crate::ui::cover;
use crate::ui::desk::{self, LEFT, TOP, WIDTH};
use crate::ui::gfx::Gfx;
use crate::ui::grid::Grid;
use crate::ui::input::{Action, Input, InputKind, Pointer};
use crate::ui::lcd::{Icon, Lcd};
use crate::ui::nav::{Entry, Hint, Screen, Transition};
use crate::ui::text_entry::{FIELD_H, Outcome, TextEntry, draw_field, keyboard_top};
use crate::ui::{self, Rect, W, hit, scroll};

const FIELD: Rect = Rect::new(LEFT, TOP + 86.0, WIDTH, FIELD_H);
/// The most characters a query can have.
const MAX_QUERY_CHARS: usize = 100;

/// The count line and the grid below it.
const COUNT_Y: f32 = FIELD.y + FIELD.h + 14.0;
const GRID_TOP: f32 = COUNT_Y + 62.0;
/// How far a chosen cover reaches out of its place.
const REACH: f32 = 20.0;
/// Where the grid ends without the on-screen keyboard: at the bottom of the canvas (`ui::h`).
fn view_bottom() -> f32 {
    ui::h() - 24.0
}

/// What has focus: the field, being typed into, or the results.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Focus {
    Field,
    Results,
}

pub struct Search {
    entry: TextEntry,
    focus: Focus,
    games: Vec<GameRow>,
    /// How many Games are visible, for the empty query's hint; read with the results so `draw()`
    /// never queries the database (NFR-3).
    total: usize,
    /// The `Ctx::revision` the results were loaded at.
    revision: Option<u64>,
    /// The layout for `Ctx::games_per_row` as last seen; a change refits it (FR-UI-7).
    grid: Grid,
    /// The focused result, while the results have focus.
    grid_focus: usize,
    scroll: f32,
    /// The canvas height (`ui::h`) `scroll` was last fitted at; a resize refits it in `draw`.
    scroll_h: f32,
    hits: Vec<(Rect, usize)>,
    /// What the player last used, as of the last input or frame: on a controller the field has
    /// the on-screen keyboard.
    kind: InputKind,
}

impl Search {
    /// An empty query with the field focused.
    pub fn new(ctx: &Ctx) -> Search {
        let mut search = Search {
            entry: TextEntry::new("", MAX_QUERY_CHARS),
            focus: Focus::Field,
            games: Vec::new(),
            total: 0,
            revision: None,
            grid: Grid::new(ctx.games_per_row),
            grid_focus: 0,
            scroll: 0.0,
            scroll_h: ui::h(),
            hits: Vec::new(),
            kind: ctx.input_kind,
        };
        search.reload(ctx);
        search
    }

    fn query(&self) -> &str {
        self.entry.text()
    }

    /// Runs the query again, keeping focus on the same Game if it still matches.
    fn reload(&mut self, ctx: &Ctx) {
        let games = ctx.library.search(self.query()).unwrap_or_else(|e| {
            eprintln!("panthalassa: {e}");
            Vec::new()
        });
        self.grid_focus = refocus(&self.games, self.grid_focus, &games);
        self.games = games;
        self.total = ctx.library.visible_count().unwrap_or_else(|e| {
            eprintln!("panthalassa: {e}");
            0
        });
        self.revision = Some(ctx.revision);
        // The previous frame's hit rects may point at Games that moved or went: drop them until the
        // next draw.
        self.hits.clear();
        if self.games.is_empty() {
            self.focus = Focus::Field;
        }
        self.scroll = scroll::clamp(self.scroll, self.content_h(), self.bottom() - GRID_TOP);
        self.reveal_focus();
    }

    fn reload_if_changed(&mut self, ctx: &Ctx) {
        if self.revision != Some(ctx.revision) {
            self.reload(ctx);
        }
    }

    /// Follows a change to the Games per row, made in Settings while Search was open below it: the
    /// same result keeps focus and is scrolled into view (FR-UI-7).
    fn sync_grid(&mut self, ctx: &Ctx) {
        let grid = Grid::new(ctx.games_per_row);
        if grid != self.grid {
            self.grid = grid;
            // The previous frame's hit rects are for the old layout.
            self.hits.clear();
            self.reveal_focus();
        }
    }

    /// The query changed: match it afresh, from the first result.
    fn requery(&mut self, ctx: &Ctx) {
        self.grid_focus = 0;
        self.scroll = 0.0;
        self.games.clear();
        self.reload(ctx);
    }

    /// Moves focus into the results, if there are any.
    fn enter_results(&mut self) {
        if !self.games.is_empty() {
            self.focus = Focus::Results;
            self.reveal_focus();
        }
    }

    /// Whether the on-screen keyboard is docked at the bottom: while the field has focus on a
    /// controller.
    fn keyboard_shown(&self) -> bool {
        self.focus == Focus::Field && self.kind == InputKind::Controller
    }

    /// Where the grid ends: above the on-screen keyboard while it shows.
    fn bottom(&self) -> f32 {
        if self.keyboard_shown() {
            keyboard_top() - 4.0
        } else {
            view_bottom()
        }
    }

    fn content_h(&self) -> f32 {
        self.grid.content_h(self.games.len())
    }

    fn reveal_focus(&mut self) {
        let row = (self.grid_focus / self.grid.cols) as f32;
        let view = self.bottom() - GRID_TOP;
        let s = scroll::keep_visible(
            self.scroll,
            row * self.grid.pitch_y - REACH,
            2.0 * REACH + self.grid.cover_h,
            view,
        );
        self.scroll = scroll::clamp(s, self.content_h(), view);
        self.scroll_h = ui::h();
    }

    /// After a resize (`ui::h` changed), scrolls again so the focused Game shows and no space is
    /// left below the last row.
    fn refit(&mut self) {
        if self.scroll_h != ui::h() {
            self.reveal_focus();
        }
    }

    /// Confirm or a click on a result opens its Details Page (FR-DET-1).
    fn confirm(&self, ctx: &mut Ctx) -> Transition {
        match self.games.get(self.grid_focus) {
            Some(game) => Transition::Push(Box::new(DetailsPage::new(game.clone(), ctx))),
            None => Transition::None,
        }
    }

    /// Options or a right-click on a result opens its Options Menu (FR-DET-3).
    fn options(&self, ctx: &Ctx) -> Transition {
        match self.games.get(self.grid_focus) {
            Some(game) => Transition::Push(Box::new(OptionsMenu::new(game.clone(), ctx))),
            None => Transition::None,
        }
    }

    /// The result under the pointer, focused.
    fn focus_at(&mut self, x: f32, y: f32) -> bool {
        match hit(&self.hits, x, y) {
            Some(i) if i < self.games.len() => {
                self.grid_focus = i;
                true
            }
            _ => false,
        }
    }

    /// Back from the field clears a non-empty query first, and closes Search once it is empty.
    fn back_from_field(&mut self, ctx: &Ctx) -> Transition {
        if self.query().is_empty() {
            return Transition::Pop;
        }
        self.entry = TextEntry::new("", MAX_QUERY_CHARS);
        self.requery(ctx);
        Transition::None
    }

    fn handle_field(&mut self, input: Input, ctx: &mut Ctx) -> Transition {
        match input {
            Input::Action(Action::Back) => return self.back_from_field(ctx),
            Input::Action(Action::Search) => {}
            Input::Pointer(Pointer::Click { x, y } | Pointer::RightClick { x, y })
                if self.focus_at(x, y) || FIELD.contains(x, y) =>
            {
                return self.handle_pointer(input, ctx);
            }
            Input::Pointer(Pointer::Wheel { .. }) => return self.handle_pointer(input, ctx),
            // The on-screen keyboard takes the rest: its keys, Y, X, and Start or Done to finish.
            _ if self.keyboard_shown() => match self.entry.handle(input) {
                Outcome::Changed => self.requery(ctx),
                Outcome::Submit => self.enter_results(),
                Outcome::None | Outcome::Cancel => {}
            },
            Input::Action(Action::Down | Action::Start) => self.enter_results(),
            Input::Text(_) => {
                if self.entry.handle(input) == Outcome::Changed {
                    self.requery(ctx);
                }
            }
            _ => return self.handle_pointer(input, ctx),
        }
        Transition::None
    }

    fn handle_results(&mut self, input: Input, ctx: &mut Ctx) -> Transition {
        match input {
            Input::Action(Action::Back) => return Transition::Pop,
            Input::Action(Action::Search) => self.focus = Focus::Field,
            Input::Action(Action::Up) if self.grid_focus < self.grid.cols => self.focus = Focus::Field,
            Input::Action(dir) if dir.is_direction() => {
                self.grid_focus = step(self.grid_focus, self.games.len(), self.grid.cols, dir);
                self.reveal_focus();
            }
            Input::Action(key) if is_page_key(key) => {
                let rows = rows_shown(self.bottom() - GRID_TOP, &self.grid);
                self.grid_focus = page(self.grid_focus, self.games.len(), self.grid.cols, rows, key);
                self.reveal_focus();
            }
            Input::Action(Action::Confirm) => return self.confirm(ctx),
            Input::Action(Action::Options) => return self.options(ctx),
            Input::Pointer(Pointer::Move { x, y }) => {
                self.focus_at(x, y);
            }
            _ => return self.handle_pointer(input, ctx),
        }
        Transition::None
    }

    /// The mouse, wherever focus is: a click on a result opens it and a right-click its Options
    /// Menu, a click on the field focuses it, and the wheel scrolls.
    fn handle_pointer(&mut self, input: Input, ctx: &mut Ctx) -> Transition {
        match input {
            Input::Pointer(Pointer::Click { x, y }) if self.focus_at(x, y) => {
                self.focus = Focus::Results;
                return self.confirm(ctx);
            }
            Input::Pointer(Pointer::RightClick { x, y }) if self.focus_at(x, y) => {
                self.focus = Focus::Results;
                return self.options(ctx);
            }
            Input::Pointer(Pointer::Click { x, y }) if FIELD.contains(x, y) => self.focus = Focus::Field,
            Input::Pointer(Pointer::Wheel { dy }) => {
                let view = self.bottom() - GRID_TOP;
                // Half a row per wheel notch.
                let wheel_step = self.grid.pitch_y / 2.0;
                self.scroll = scroll::clamp(self.scroll - dy * wheel_step, self.content_h(), view);
                self.scroll_h = ui::h();
            }
            _ => {}
        }
        Transition::None
    }

    /// What the handheld shows, and where on the canvas the shark looks.
    fn shown(&self) -> (Shown<'_>, (f32, f32)) {
        let field = (LEFT + 200.0, FIELD.y + FIELD.h / 2.0);
        let Some(game) = self.games.get(self.grid_focus) else {
            let line = if self.query().trim().is_empty() {
                "Search"
            } else {
                "Nothing found"
            };
            return (Shown::Lcd(Lcd::icon(Icon::Lens, line, "")), field);
        };
        let r = self.grid.cover(self.grid_focus, GRID_TOP - self.scroll);
        let at = match self.focus {
            Focus::Field => field,
            Focus::Results => (r.x + r.w / 2.0, r.y + r.h / 2.0),
        };
        (Shown::Game(game), at)
    }

    /// Draws the covers, the focused one larger.
    fn draw_results(&mut self, gfx: &mut Gfx<'_>, ctx: &Ctx) {
        let bottom = if self.keyboard_shown() {
            self.bottom()
        } else {
            ui::h()
        };
        let clip_top = GRID_TOP - REACH;
        gfx.clip(Some(Rect::new(0.0, clip_top, W, bottom - clip_top)));
        let grid = self.grid;
        let first_row = ((self.scroll - REACH) / grid.pitch_y).floor().max(0.0) as usize;
        let last_row = ((self.scroll + bottom - GRID_TOP) / grid.pitch_y).ceil() as usize;
        let shown = first_row * grid.cols..((last_row + 1) * grid.cols).min(self.games.len());
        let chosen = self.focus == Focus::Results && shown.contains(&self.grid_focus);
        let chosen = chosen.then_some(self.grid_focus);
        // The chosen cover, which reaches over its neighbours, comes last.
        let others = shown.filter(|&i| Some(i) != chosen);
        for i in others.chain(chosen) {
            let r = grid.cover(i, GRID_TOP - self.scroll);
            let game = &self.games[i];
            let art = ctx.artwork.cover(&ctx.library, game);
            let grown = if Some(i) == chosen { 1.0 } else { 0.0 };
            draw_cover(gfx, r, game, &art, grown, Some(&game.system));
            let (y, end) = (r.y.max(clip_top), (r.y + r.h).min(bottom));
            self.hits.push((Rect::new(r.x, y, r.w, end - y), i));
        }
        gfx.clip(None);
    }

    fn draw_desk(&mut self, gfx: &mut Gfx<'_>, ctx: &Ctx, look: Palette) {
        desk::heading(gfx, look, "Search", WIDTH);
        let active = self.focus == Focus::Field;
        draw_field(gfx, FIELD, look, "Search Games", self.query(), active);
        let line = if self.games.is_empty() {
            message(self.query(), self.total)
        } else {
            count(self.games.len())
        };
        desk::lines(gfx, (LEFT, COUNT_Y), WIDTH, 2, desk::lead(look), &line);
        self.draw_results(gfx, ctx);
        if self.keyboard_shown() {
            self.entry.draw_keyboard(gfx, look);
        }
        if let Some(game) = self.games.get(self.grid_focus) {
            let secs = game.playtime_secs;
            let playtime = cover::shows_playtime(ctx.show_playtime, secs);
            behind::caption(gfx, look, game, playtime);
        }
    }
}

/// The count line over the results: "7 Games", singular when one.
fn count(n: usize) -> String {
    match n {
        1 => "1 Game".to_owned(),
        n => format!("{n} Games"),
    }
}

/// The message shown instead of the results: a hint while the query is empty, else that nothing
/// matched.
fn message(query: &str, total: usize) -> String {
    if query.trim().is_empty() {
        format!("Type to search {total} Games")
    } else {
        format!("No Games match “{query}”")
    }
}

impl Screen for Search {
    fn title(&self) -> &str {
        "Search"
    }

    fn handle(&mut self, input: Input, ctx: &mut Ctx) -> Transition {
        self.kind = ctx.input_kind;
        self.sync_grid(ctx);
        self.reload_if_changed(ctx);
        match self.focus {
            Focus::Field => self.handle_field(input, ctx),
            Focus::Results => self.handle_results(input, ctx),
        }
    }

    fn draw(&mut self, gfx: &mut Gfx<'_>, ctx: &Ctx) {
        self.kind = ctx.input_kind;
        self.sync_grid(ctx);
        self.reload_if_changed(ctx);
        self.refit();
        self.hits.clear();
        let (shown, at) = self.shown();
        let moment = ctx.behind.desk(ctx, &shown, at);
        behind::draw_desk(gfx, ctx, &moment.frame, &shown);
        if !moment.covered {
            gfx.with_layer(moment.words, |gfx| self.draw_desk(gfx, ctx, moment.look));
        }
    }

    fn hints(&self) -> Vec<Hint> {
        let mut hints = Vec::new();
        match self.focus {
            // The on-screen keyboard's own hints, but Start goes to the results, and only when
            // there are any, and Back closes as everywhere else on Search.
            Focus::Field if self.keyboard_shown() => {
                let keys = TextEntry::hints(InputKind::Controller, "Results");
                hints.extend(keys.into_iter().filter(|h| match h.actions {
                    [Action::Back] => false,
                    [Action::Start] => !self.games.is_empty(),
                    _ => true,
                }));
            }
            Focus::Field => {
                if !self.games.is_empty() {
                    hints.push(Hint::new(&[Action::Down], "Results"));
                }
            }
            Focus::Results => {
                hints.push(Hint::new(&[Action::Confirm], "Details"));
                hints.push(Hint::new(&[Action::Options], "Options"));
            }
        }
        hints.push(Hint::new(&[Action::Back], "Close"));
        hints
    }

    fn text_input(&self) -> bool {
        self.focus == Focus::Field
    }

    fn entry(&self) -> Option<Entry> {
        Some(Entry::Search)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::FoundGame;
    use crate::ui::input::TextInput;
    use crate::ui::text_entry::Key;

    /// A library with these SNES Games, in a temp Games Root, the player on the keyboard.
    fn ctx_with(titles: &[&str]) -> (tempfile::TempDir, Ctx) {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = Ctx::empty();
        ctx.games_root = dir.path().to_owned();
        ctx.input_kind = InputKind::Keyboard;
        let found: Vec<_> = titles
            .iter()
            .map(|t| FoundGame {
                system: "snes",
                rel_path: format!("snes/{t}.sfc"),
                title: (*t).to_owned(),
            })
            .collect();
        ctx.library.sync_system("snes", &found, 0).unwrap();
        (dir, ctx)
    }

    fn type_text(search: &mut Search, text: &str, ctx: &mut Ctx) {
        for ch in text.chars() {
            search.handle(Input::Text(TextInput::Char(ch)), ctx);
        }
    }

    fn act(search: &mut Search, action: Action, ctx: &mut Ctx) -> Transition {
        search.handle(Input::Action(action), ctx)
    }

    fn titles(search: &Search) -> Vec<&str> {
        search.games.iter().map(|g| g.title.as_str()).collect()
    }

    #[test]
    fn typing_filters_the_results_live() {
        let (_dir, mut ctx) = ctx_with(&["Super Mario World", "Paper Mario", "Zelda"]);
        let mut search = Search::new(&ctx);
        assert!(search.text_input(), "the field starts focused");
        type_text(&mut search, "m", &mut ctx);
        assert_eq!(titles(&search), ["Paper Mario", "Super Mario World"]);
        type_text(&mut search, "ario w", &mut ctx);
        assert_eq!(titles(&search), ["Super Mario World"]);
        search.handle(Input::Text(TextInput::Backspace), &mut ctx);
        search.handle(Input::Text(TextInput::Backspace), &mut ctx);
        assert_eq!(titles(&search), ["Paper Mario", "Super Mario World"]);
    }

    #[test]
    fn down_or_enter_moves_into_the_results_and_up_from_the_top_row_back() {
        let titles: Vec<String> = (0..10).map(|i| format!("Game {i:02}")).collect();
        let titles: Vec<&str> = titles.iter().map(String::as_str).collect();
        let (_dir, mut ctx) = ctx_with(&titles);
        let mut search = Search::new(&ctx);
        type_text(&mut search, "game", &mut ctx);
        for into in [Action::Down, Action::Start] {
            act(&mut search, into, &mut ctx);
            assert!(!search.text_input(), "{into:?} leaves the field");
            assert_eq!(search.hints()[0], Hint::new(&[Action::Confirm], "Details"));
            act(&mut search, Action::Down, &mut ctx);
            assert_eq!(search.grid_focus, 6, "Down moves a row in the results");
            act(&mut search, Action::Up, &mut ctx);
            assert!(
                !search.text_input(),
                "Up from the second row stays in the results"
            );
            act(&mut search, Action::Up, &mut ctx);
            assert!(search.text_input(), "Up from the top row goes back to the field");
            assert_eq!(search.query(), "game", "and keeps the query");
        }
    }

    #[test]
    fn with_5_games_per_row_down_moves_by_5_and_up_from_the_top_row_goes_to_the_field() {
        let titles: Vec<String> = (0..10).map(|i| format!("Game {i:02}")).collect();
        let titles: Vec<&str> = titles.iter().map(String::as_str).collect();
        let (_dir, mut ctx) = ctx_with(&titles);
        ctx.games_per_row = 5;
        let mut search = Search::new(&ctx);
        type_text(&mut search, "game", &mut ctx);
        act(&mut search, Action::Down, &mut ctx);
        act(&mut search, Action::Down, &mut ctx);
        assert_eq!(search.grid_focus, 5);
        act(&mut search, Action::Up, &mut ctx);
        assert!(!search.text_input(), "Up from Game 6 stays in the results");
        assert_eq!(search.grid_focus, 0);
        act(&mut search, Action::Up, &mut ctx);
        assert!(search.text_input(), "Up from the top row goes to the field");
    }

    /// The player changes the Games per row in Settings, opened over Search: back on Search, the
    /// same result has focus, in view in the new layout.
    #[test]
    fn a_change_to_the_games_per_row_keeps_the_focused_result_and_scrolls_to_it() {
        let (_dir, mut ctx, mut search) = search_scrolled_to_the_end();
        let end_at_8 = search.scroll;
        ctx.set_games_per_row(5);
        search.handle(Input::Pointer(Pointer::Move { x: 0.0, y: 0.0 }), &mut ctx);
        assert_eq!((search.grid.cols, search.grid_focus), (5, 49));
        assert_eq!(
            search.scroll,
            last_end(&search) - (1056.0 - GRID_TOP),
            "the last row shows"
        );
        assert!(search.scroll > end_at_8);
    }

    #[test]
    fn confirm_on_a_result_opens_its_details_page_and_options_its_options_menu() {
        let (_dir, mut ctx) = ctx_with(&["Super Mario World", "Paper Mario"]);
        let mut search = Search::new(&ctx);
        type_text(&mut search, "mario", &mut ctx);
        act(&mut search, Action::Down, &mut ctx);
        act(&mut search, Action::Right, &mut ctx);
        let Transition::Push(page) = act(&mut search, Action::Confirm, &mut ctx) else {
            panic!("Confirm should open the Details Page");
        };
        assert_eq!(page.title(), "Super Mario World");
        assert!(ctx.play.is_none() && ctx.launch.is_none(), "Confirm doesn't play");
        let Transition::Push(menu) = act(&mut search, Action::Options, &mut ctx) else {
            panic!("Options should open the Options Menu");
        };
        assert_eq!(menu.title(), "Super Mario World");
        assert_eq!(search.query(), "mario", "the query survives the visit");
        assert!(!search.text_input(), "and so does the focus");
    }

    #[test]
    fn back_from_the_field_clears_the_query_then_closes() {
        let (_dir, mut ctx) = ctx_with(&["Zelda"]);
        let mut search = Search::new(&ctx);
        type_text(&mut search, "ze", &mut ctx);
        assert!(matches!(
            act(&mut search, Action::Back, &mut ctx),
            Transition::None
        ));
        assert_eq!((search.query(), search.games.len()), ("", 0));
        assert!(matches!(
            act(&mut search, Action::Back, &mut ctx),
            Transition::Pop
        ));
    }

    #[test]
    fn back_from_the_results_closes() {
        let (_dir, mut ctx) = ctx_with(&["Zelda"]);
        let mut search = Search::new(&ctx);
        type_text(&mut search, "ze", &mut ctx);
        act(&mut search, Action::Down, &mut ctx);
        assert!(matches!(
            act(&mut search, Action::Back, &mut ctx),
            Transition::Pop
        ));
    }

    #[test]
    fn search_from_the_results_refocuses_the_field() {
        let (_dir, mut ctx) = ctx_with(&["Zelda"]);
        let mut search = Search::new(&ctx);
        type_text(&mut search, "ze", &mut ctx);
        act(&mut search, Action::Down, &mut ctx);
        act(&mut search, Action::Search, &mut ctx);
        assert!(search.text_input());
        assert!(matches!(
            act(&mut search, Action::Search, &mut ctx),
            Transition::None
        ));
        assert!(search.text_input(), "Search in the field stays there");
    }

    #[test]
    fn an_empty_query_hints_at_the_visible_count_and_no_match_says_so() {
        let (_dir, mut ctx) = ctx_with(&["Zelda", "Metroid", "F-Zero"]);
        let mut search = Search::new(&ctx);
        assert_eq!(message(search.query(), search.total), "Type to search 3 Games");
        act(&mut search, Action::Down, &mut ctx);
        assert!(search.text_input(), "with no results Down stays in the field");
        assert_eq!(search.hints(), [Hint::new(&[Action::Back], "Close")]);
        type_text(&mut search, "kirby", &mut ctx);
        assert!(search.games.is_empty());
        assert_eq!(message(search.query(), search.total), "No Games match “kirby”");
        act(&mut search, Action::Start, &mut ctx);
        assert!(search.text_input(), "with no results Enter stays in the field");
    }

    #[test]
    fn the_field_hints_lead_to_the_results_when_there_are_any() {
        let (_dir, mut ctx) = ctx_with(&["Zelda"]);
        let mut search = Search::new(&ctx);
        type_text(&mut search, "z", &mut ctx);
        assert_eq!(
            search.hints(),
            [
                Hint::new(&[Action::Down], "Results"),
                Hint::new(&[Action::Back], "Close")
            ]
        );
    }

    #[test]
    fn a_hidden_game_never_shows_or_counts() {
        let (_dir, mut ctx) = ctx_with(&["Zelda", "Zelda II"]);
        let mut search = Search::new(&ctx);
        type_text(&mut search, "zelda", &mut ctx);
        let id = search.games.iter().find(|g| g.title == "Zelda II").unwrap().id;
        ctx.library.set_hidden(id, true).unwrap();
        ctx.revision += 1;
        act(&mut search, Action::Down, &mut ctx);
        assert_eq!(
            titles(&search),
            ["Zelda"],
            "the results reload when the library changes"
        );
        assert_eq!(Search::new(&ctx).total, 1, "nor counts in the empty query's hint");
    }

    /// The same library with the player on a controller.
    fn pad_ctx_with(titles: &[&str]) -> (tempfile::TempDir, Ctx) {
        let (dir, mut ctx) = ctx_with(titles);
        ctx.input_kind = InputKind::Controller;
        (dir, ctx)
    }

    #[test]
    fn on_a_controller_the_field_types_with_the_on_screen_keyboard() {
        let (_dir, mut ctx) = pad_ctx_with(&["Quest", "Q Bert"]);
        let mut search = Search::new(&ctx);
        assert!(search.keyboard_shown() && search.text_input());
        assert_eq!(
            search.bottom(),
            keyboard_top() - 4.0,
            "the results end above the keyboard"
        );
        act(&mut search, Action::Confirm, &mut ctx);
        assert_eq!(search.query(), "q", "A types the focused key");
        assert_eq!(titles(&search), ["Q Bert", "Quest"]);
        act(&mut search, Action::Sort, &mut ctx);
        assert_eq!(search.query(), "q ", "X types a space");
        act(&mut search, Action::Options, &mut ctx);
        assert_eq!(search.query(), "q", "Y erases");
        act(&mut search, Action::Down, &mut ctx);
        assert!(search.keyboard_shown(), "Down moves over the keys");
        assert_eq!(search.entry.focused(), Key::Char('a'));
    }

    #[test]
    fn start_or_done_moves_into_the_results_and_up_from_the_top_row_brings_the_keyboard_back() {
        let (_dir, mut ctx) = pad_ctx_with(&["Quest"]);
        let mut search = Search::new(&ctx);
        act(&mut search, Action::Confirm, &mut ctx);
        act(&mut search, Action::Start, &mut ctx);
        assert!(
            !search.keyboard_shown() && !search.text_input(),
            "Start finishes typing"
        );
        assert_eq!(search.bottom(), view_bottom());
        act(&mut search, Action::Up, &mut ctx);
        assert!(
            search.keyboard_shown(),
            "Up from the top row brings the keyboard back"
        );
        // Down to the bottom row, then round to Done.
        for dir in [Action::Down, Action::Down, Action::Down, Action::Left] {
            act(&mut search, dir, &mut ctx);
        }
        assert_eq!(search.entry.focused(), Key::Done);
        act(&mut search, Action::Confirm, &mut ctx);
        assert!(
            !search.keyboard_shown() && !search.text_input(),
            "Done finishes typing"
        );
    }

    #[test]
    fn done_with_no_results_stays_in_the_field() {
        let (_dir, mut ctx) = pad_ctx_with(&["Quest"]);
        let mut search = Search::new(&ctx);
        act(&mut search, Action::Start, &mut ctx);
        assert!(search.keyboard_shown());
    }

    #[test]
    fn back_on_the_on_screen_keyboard_clears_then_closes() {
        let (_dir, mut ctx) = pad_ctx_with(&["Quest"]);
        let mut search = Search::new(&ctx);
        act(&mut search, Action::Confirm, &mut ctx);
        assert!(matches!(
            act(&mut search, Action::Back, &mut ctx),
            Transition::None
        ));
        assert_eq!(search.query(), "");
        assert!(matches!(
            act(&mut search, Action::Back, &mut ctx),
            Transition::Pop
        ));
    }

    #[test]
    fn the_keyboard_follows_the_input_kind_mid_way() {
        let (_dir, mut ctx) = pad_ctx_with(&["Quest"]);
        let mut search = Search::new(&ctx);
        act(&mut search, Action::Confirm, &mut ctx);
        ctx.input_kind = InputKind::Keyboard;
        act(&mut search, Action::Down, &mut ctx);
        assert!(!search.text_input(), "on the keyboard Down goes into the results");
        act(&mut search, Action::Up, &mut ctx);
        assert!(search.text_input() && !search.keyboard_shown());
        ctx.input_kind = InputKind::Controller;
        act(&mut search, Action::Down, &mut ctx);
        assert!(
            search.keyboard_shown(),
            "back on the controller Down moves over the keys"
        );
    }

    #[test]
    fn the_on_screen_keyboard_hints_end_with_results_and_close() {
        let (_dir, mut ctx) = pad_ctx_with(&["Quest"]);
        let mut search = Search::new(&ctx);
        let texts = |search: &Search| search.hints().iter().map(|h| h.text).collect::<Vec<_>>();
        assert_eq!(texts(&search), ["Type", "Delete", "Close"]);
        act(&mut search, Action::Confirm, &mut ctx);
        assert_eq!(texts(&search), ["Type", "Delete", "Results", "Close"]);
        assert_eq!(search.hints()[2], Hint::new(&[Action::Start], "Results"));
    }

    #[test]
    fn a_click_on_a_result_opens_it_from_the_field_or_the_results() {
        let (_dir, mut ctx) = ctx_with(&["Super Mario World", "Paper Mario"]);
        let mut search = Search::new(&ctx);
        type_text(&mut search, "mario", &mut ctx);
        search.hits = vec![(Rect::new(300.0, 200.0, 50.0, 50.0), 1)];
        let click = Input::Pointer(Pointer::Click { x: 310.0, y: 210.0 });
        let move_over = Input::Pointer(Pointer::Move { x: 310.0, y: 210.0 });
        search.handle(move_over, &mut ctx);
        assert!(
            search.text_input(),
            "hovering a result doesn't take focus from the field"
        );
        let Transition::Push(page) = search.handle(click, &mut ctx) else {
            panic!("a click on a result should open its Details Page");
        };
        assert_eq!(page.title(), "Super Mario World");
        assert!(!search.text_input(), "and focuses it, for coming back");
        let right_click = Input::Pointer(Pointer::RightClick { x: 310.0, y: 210.0 });
        let Transition::Push(menu) = search.handle(right_click, &mut ctx) else {
            panic!("a right-click on a result should open its Options Menu");
        };
        assert_eq!(menu.title(), "Super Mario World");
        let miss = Input::Pointer(Pointer::Click { x: 10.0, y: 900.0 });
        assert!(matches!(search.handle(miss, &mut ctx), Transition::None));
    }

    #[test]
    fn a_click_on_the_field_focuses_it() {
        let (_dir, mut ctx) = pad_ctx_with(&["Quest"]);
        let mut search = Search::new(&ctx);
        act(&mut search, Action::Confirm, &mut ctx);
        act(&mut search, Action::Start, &mut ctx);
        assert!(!search.text_input());
        let click = Input::Pointer(Pointer::Click {
            x: FIELD.x + 100.0,
            y: FIELD.y + 40.0,
        });
        search.handle(click, &mut ctx);
        assert!(search.text_input());
        assert!(
            search.keyboard_shown(),
            "on a controller with the on-screen keyboard"
        );
        search.handle(click, &mut ctx);
        assert_eq!(search.query(), "q", "a click on the field types nothing");
    }

    #[test]
    fn the_count_line_is_singular_for_one_game() {
        assert_eq!(count(1), "1 Game");
        assert_eq!(count(7), "7 Games");
    }

    #[test]
    fn on_a_taller_canvas_the_results_and_the_keyboard_follow_the_bottom() {
        assert_eq!((view_bottom(), keyboard_top()), (1056.0, 673.0));
        ui::with_h(1200.0, || {
            assert_eq!((view_bottom(), keyboard_top()), (1176.0, 793.0));
            let (_dir, mut ctx) = pad_ctx_with(&["Quest"]);
            let mut search = Search::new(&ctx);
            assert_eq!(search.bottom(), keyboard_top() - 4.0);
            act(&mut search, Action::Confirm, &mut ctx);
            act(&mut search, Action::Start, &mut ctx);
            assert_eq!(search.bottom(), 1176.0);
        });
    }

    /// How far down the chosen cover of the last row reaches, in content coordinates.
    fn last_end(search: &Search) -> f32 {
        let rows = search.games.len().div_ceil(search.grid.cols) - 1;
        rows as f32 * search.grid.pitch_y + search.grid.cover_h + REACH
    }

    /// 50 results (9 rows) with the last one focused and in view.
    fn search_scrolled_to_the_end() -> (tempfile::TempDir, Ctx, Search) {
        let titles: Vec<String> = (0..50).map(|n| format!("Game {n:02}")).collect();
        let titles: Vec<&str> = titles.iter().map(String::as_str).collect();
        let (dir, mut ctx) = ctx_with(&titles);
        let mut search = Search::new(&ctx);
        type_text(&mut search, "game", &mut ctx);
        assert_eq!(search.games.len(), 50);
        act(&mut search, Action::Down, &mut ctx);
        search.grid_focus = 49;
        search.reveal_focus();
        (dir, ctx, search)
    }

    #[test]
    fn a_taller_canvas_scrolls_the_results_less_and_a_resize_refits_them() {
        let (_dir, _ctx, mut search) = search_scrolled_to_the_end();
        assert_eq!(search.focus, Focus::Results);
        assert_eq!(search.scroll, last_end(&search) - (1056.0 - GRID_TOP));
        ui::with_h(1200.0, || {
            search.refit();
            assert_eq!(search.scroll, search.content_h() - (1176.0 - GRID_TOP));
        });
        search.refit();
        assert_eq!(
            search.scroll,
            last_end(&search) - (1056.0 - GRID_TOP),
            "no more than the last row"
        );
        // Wheeled away from the focused Game: an unchanged height leaves the scroll alone.
        search.scroll = 0.0;
        search.refit();
        assert_eq!(search.scroll, 0.0);
    }
}
