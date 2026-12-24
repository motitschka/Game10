//! A System's Console Page (FR-CAR-3): its Games in the global sort order as a row of covers on the
//! System's islet, after `design/panthalassa/32-checker-bay.html`. All of them in a grid, where they
//! are sorted, are one button away.

use std::path::Path;
use std::time::Instant;

use super::behind::{
    self, BOX, BOX_LEFT, BOX_W, Behind, Face, Jolt, Moment, Page, box_with_title, middle_dy,
};
use super::details::DetailsPage;
use super::game_grid::{Dating, GameGrid, is_release, refocus};
use super::home::tilde;
use super::options::OptionsMenu;
use crate::ctx::Ctx;
use crate::library::db::{GameRow, Library, SortOrder};
use crate::scene::Scene;
use crate::systems::{self, System};
use crate::ui::bay::{self, NAVY, Palette, STEP, YELLOW, names, words};
use crate::ui::cover::ellipsize;
use crate::ui::gfx::{Align, Gfx};
use crate::ui::input::{Action, Input, Pointer, glyph_label};
use crate::ui::nav::{Hint, Screen, Transition};
use crate::ui::scroll::Notches;
use crate::ui::text::Weight;
use crate::ui::theme::Colour;
use crate::ui::{Rect, hit};

/// The System's name and the line under it: their tops on the 1080 design and heights.
const NAME: (f32, f32) = (144.0, 54.0);
const LINE: (f32, f32) = (202.0, 34.0);
/// The notice of a missing Standalone Emulator, under the line.
const NOTICE: (f32, f32) = (256.0, 56.0);

/// How many Games Page Up and Page Down go along the row: as many as are in the picture.
const PAGE: usize = 5;

/// "12 games", "1 game" or "No games".
pub fn count_label(games: usize) -> String {
    match games {
        0 => "No games".to_owned(),
        1 => "1 game".to_owned(),
        n => format!("{n} games"),
    }
}

/// The empty-state hint for a System with no Games, naming its folder under the Games Root
/// (FR-CAR-4, US-11).
fn empty_hint(system: &System, games_root: &Path, home: Option<&Path>) -> String {
    let path = tilde(&games_root.join(system.id), home);
    format!("Put {} games in {path}", system.name)
}

/// `text` in at most `max` lines no wider than `width`. A path that is wider than a line starts on its
/// own and is broken after slashes, so that it keeps its last folder.
fn path_lines(text: &str, width: f32, max: usize, mut measure: impl FnMut(&str) -> f32) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split_inclusive(' ') {
        let is_long = measure(word.trim_end()) > width;
        let parts: Vec<&str> = if is_long {
            word.split_inclusive('/').collect()
        } else {
            vec![word]
        };
        for (i, part) in parts.into_iter().enumerate() {
            let is_last = lines.len() == max;
            let starts_anew = is_long && i == 0;
            match lines.last_mut() {
                Some(line)
                    if line.is_empty()
                        || is_last
                        || (!starts_anew && measure(format!("{line}{part}").trim_end()) <= width) =>
                {
                    line.push_str(part);
                }
                _ => lines.push(part.to_owned()),
            }
        }
    }
    let lines = lines.iter();
    lines
        .map(|line| ellipsize(line.trim_end(), width, &mut measure))
        .collect()
}

/// All Games of `system` in a grid in the global sort order, which can be changed there (FR-CAR-5).
pub fn grid(system: &'static System, ctx: &Ctx) -> Box<dyn Screen> {
    let id = system.id;
    let source = Box::new(move |library: &Library, order| library.system_games(id, order));
    let hint = empty_hint(system, &ctx.games_root, dirs::home_dir().as_deref());
    Box::new(GameGrid::new(system.name, source).sortable(Colour::hex(system.colour), hint, system))
}

/// The scene's islands of the Shelves, for a page shown before Home ever was.
pub fn new_scene(ctx: &Ctx) -> Scene {
    let shelves = vec![Vec::new(); ctx.home_shelves.shown().count()];
    Scene::new(shelves, ctx.evening, !ctx.animate)
}

pub struct ConsolePage {
    behind: Behind,
    system: &'static System,
    games: Vec<GameRow>,
    /// The `Ctx::revision` the Games were loaded at; `None` loads them again.
    revision: Option<u64>,
    order: SortOrder,
    dating: Dating,
    focus: usize,
    /// Whether the end of the row has already jolted the scene in this hold.
    at_the_end: bool,
    jolt: Jolt,
    notches: Notches,
    /// The colours it was last drawn in.
    look: Palette,
    hits: Vec<(Rect, usize)>,
    /// Whether its emulator was missing when it was last drawn.
    is_missing: bool,
}

impl ConsolePage {
    pub fn new(system: &'static System, behind: Behind) -> ConsolePage {
        ConsolePage {
            behind,
            system,
            games: Vec::new(),
            revision: None,
            order: SortOrder::default(),
            dating: Dating::default(),
            focus: 0,
            at_the_end: false,
            jolt: Jolt::REST,
            notches: Notches::default(),
            look: Palette::at(0.0),
            hits: Vec::new(),
            is_missing: false,
        }
    }

    /// Loads the Games again if they changed, keeping focus on the same one. The previous frame's hit
    /// rects may point at Games that moved or went, so they are dropped until the next draw.
    fn sync(&mut self, ctx: &Ctx, now: Instant) {
        self.is_missing = ctx.emulators.missing(self.system).is_some();
        let resort = is_release(self.order) && self.dating.is_due(ctx, now);
        if self.revision == Some(ctx.revision) && !resort {
            return;
        }
        self.hits.clear();
        self.order = ctx.library.sort_order().unwrap_or_default();
        let games = ctx.library.system_games(self.system.id, self.order);
        let games = games.unwrap_or_else(|e| {
            eprintln!("panthalassa: {e}");
            Vec::new()
        });
        self.focus = refocus(&self.games, self.focus, &games);
        self.games = games;
        self.dating.loaded(ctx);
        if resort {
            self.dating.resorted = Some(now);
        } else {
            self.dating.ask_again();
        }
        self.revision = Some(ctx.revision);
    }

    /// Goes to the `to`-th Game, which is to the left (-1) or right (1).
    fn go(&mut self, to: usize, way: i32) {
        if to == self.focus {
            // Only the first press of a hold jolts the end.
            if !std::mem::replace(&mut self.at_the_end, true) {
                self.behind.with(|scene| scene.bump(way));
            }
            return;
        }
        self.at_the_end = false;
        self.focus = to;
        self.jolt = Jolt::from(way, 0);
    }

    /// One Game to the left (-1) or right (1). A press goes round the ends as on a Shelf of Home; a
    /// held direction stops there (FR-HOME-3).
    fn step(&mut self, by: i32, repeat: bool) {
        let last = self.games.len().saturating_sub(1);
        if !repeat {
            self.at_the_end = false;
        }
        let to = match self.focus {
            0 if by < 0 && !repeat => last,
            f if f == last && by > 0 && !repeat => 0,
            f => f.saturating_add_signed(by as isize).min(last),
        };
        self.go(to, by);
    }

    fn confirm(&self, ctx: &mut Ctx) -> Transition {
        match self.games.get(self.focus) {
            Some(game) => Transition::Push(Box::new(DetailsPage::new(game.clone(), ctx))),
            None => Transition::None,
        }
    }

    fn options(&self, ctx: &Ctx) -> Transition {
        match self.games.get(self.focus) {
            Some(game) => Transition::Push(Box::new(OptionsMenu::new(game.clone(), ctx))),
            None => Transition::None,
        }
    }

    /// Whether the grid has something to show: the Games, or how to install the emulator.
    fn has_grid(&self) -> bool {
        !self.games.is_empty() || self.is_missing
    }

    fn step_scene(&mut self, ctx: &Ctx) -> Moment {
        let covers: Vec<u64> = self.games.iter().map(|g| g.id as u64).collect();
        let system = systems::index_of(self.system.id).unwrap_or(0);
        let focus = self.focus;
        let moment = self.behind.step(
            ctx,
            Page::Console,
            || new_scene(ctx),
            |scene| scene.show_console(system, &covers, focus),
        );
        self.jolt.step(ctx, moment.dt);
        self.look = moment.look;
        moment
    }

    /// Draws the System's name, how many Games it has, and whether its emulator is missing.
    fn draw_head(&self, gfx: &mut Gfx<'_>, ctx: &Ctx, look: Palette) {
        let dy = middle_dy();
        let left = bay::MARGIN;
        let style = names(44, look.ink);
        let base = gfx.baseline(NAME.0 + dy, NAME.1, style);
        gfx.text(left, base, self.system.name, style, Align::Left);
        let style = words(26, Weight::SemiBold, look.ink);
        let base = gfx.baseline(LINE.0 + dy, LINE.1, style);
        let (maker, year) = (self.system.maker.name(), self.system.year);
        let line = format!("{}, {maker}, {year}", count_label(self.games.len()));
        gfx.text(left, base, &line, style, Align::Left);
        // FR-CAR-9: what to do about it is on the grid.
        if let Some(emulator) = ctx.emulators.missing(self.system) {
            let style = words(26, Weight::SemiBold, NAVY);
            let text = format!("{} isn't installed.", emulator.name);
            let key = glyph_label(Action::Sort, ctx.input_kind, ctx.button_style);
            const HELP: &str = "How to install it";
            const PAD: f32 = 22.0;
            const GAP: f32 = 12.0;
            let (text_w, help_w) = (gfx.measure(&text, style), gfx.measure(HELP, style));
            let key_w = bay::key_cap_width(gfx, key);
            let w = PAD + text_w + GAP + key_w + GAP + help_w + PAD;
            let r = Rect::new(left, NOTICE.0 + dy, w, NOTICE.1);
            bay::panel(gfx, r, STEP, NAVY, YELLOW);
            let base = gfx.baseline(r.y, r.h, style);
            let mut x = r.x + PAD;
            gfx.text(x, base, &text, style, Align::Left);
            x += text_w + GAP;
            // On yellow the key cap is dark at any hour.
            bay::key_cap(gfx, x, r.y + r.h / 2.0, key, Palette::at(0.0));
            gfx.text(x + key_w + GAP, base, HELP, style, Align::Left);
        }
    }

    /// Draws the box about the chosen Game, or the one that says where Games go (FR-CAR-4).
    fn draw_box(&self, gfx: &mut Gfx<'_>, ctx: &Ctx, look: Palette) {
        gfx.with_layer(self.jolt.layer(middle_dy()), |gfx| {
            if let Some(game) = self.games.get(self.focus) {
                behind::game_box(gfx, look, game);
                return;
            }
            const LINE_H: f32 = 40.0;
            const LINES: usize = 3;
            let mut y = box_with_title(gfx, look, "No Games yet", 18.0 + LINES as f32 * LINE_H) + 18.0;
            let style = words(30, Weight::SemiBold, look.ink);
            let hint = empty_hint(self.system, &ctx.games_root, dirs::home_dir().as_deref());
            for line in path_lines(&hint, BOX_W, LINES, |s| gfx.measure(s, style)) {
                let base = gfx.baseline(y, LINE_H, style);
                gfx.text(BOX.x + BOX_LEFT, base, &line, style, Align::Left);
                y += LINE_H;
            }
        });
    }
}

impl Screen for ConsolePage {
    fn title(&self) -> &str {
        self.system.name
    }

    fn handle(&mut self, input: Input, ctx: &mut Ctx) -> Transition {
        self.sync(ctx, Instant::now());
        let last = self.games.len().saturating_sub(1);
        match input {
            Input::Action(Action::Back) => return Transition::Pop,
            Input::Action(Action::Confirm) => return self.confirm(ctx),
            Input::Action(Action::Options) => return self.options(ctx),
            Input::Action(Action::Sort) if self.has_grid() => {
                // The order may be another one when the grid closes.
                self.revision = None;
                return Transition::Push(grid(self.system, ctx));
            }
            Input::Action(Action::Left) => self.step(-1, ctx.repeat),
            Input::Action(Action::Right) => self.step(1, ctx.repeat),
            Input::Action(Action::First) => self.go(0, -1),
            Input::Action(Action::Last) => self.go(last, 1),
            Input::Action(Action::PageUp) => self.go(self.focus.saturating_sub(PAGE), -1),
            Input::Action(Action::PageDown) => self.go((self.focus + PAGE).min(last), 1),
            // There is only this row.
            Input::Action(Action::Up | Action::Down) if !ctx.repeat => {
                self.behind.with(Scene::stumble);
            }
            // The first click on a cover goes there, the next one opens the Game.
            Input::Pointer(Pointer::Click { x, y }) => match hit(&self.hits, x, y) {
                Some(i) if i == self.focus => return self.confirm(ctx),
                Some(i) => self.go(i, if i < self.focus { -1 } else { 1 }),
                None => {}
            },
            Input::Pointer(Pointer::RightClick { x, y }) => {
                if let Some(i) = hit(&self.hits, x, y) {
                    if i != self.focus {
                        self.go(i, if i < self.focus { -1 } else { 1 });
                    }
                    return self.options(ctx);
                }
            }
            Input::Pointer(Pointer::Wheel { dy }) => {
                let notches = self.notches.turn(dy);
                for _ in 0..notches.abs() {
                    self.step(-notches.signum(), true);
                }
            }
            _ => {}
        }
        Transition::None
    }

    fn draw(&mut self, gfx: &mut Gfx<'_>, ctx: &Ctx) {
        let now = Instant::now();
        self.sync(ctx, now);
        if is_release(self.order) {
            self.dating.keep(ctx, &self.games, now);
        }
        let Moment {
            frame, look, words, ..
        } = self.step_scene(ctx);
        behind::draw_scene(gfx, ctx, &frame, |cover| {
            let game = self.games.iter().find(|g| g.id as u64 == cover);
            game.map(Face::Game)
        });
        gfx.with_layer(words, |gfx| {
            self.draw_head(gfx, ctx, look);
            self.draw_box(gfx, ctx, look);
        });
        let covers: Vec<u64> = self.games.iter().map(|g| g.id as u64).collect();
        self.hits = behind::covers_at(&frame, &covers);
    }

    fn bay(&self) -> Option<Palette> {
        Some(self.look)
    }

    fn hints(&self) -> Vec<Hint> {
        let mut hints = Vec::new();
        if !self.games.is_empty() {
            hints.push(Hint::new(&[Action::Confirm], "Details"));
            hints.push(Hint::new(&[Action::Options], "Options"));
        }
        if self.has_grid() {
            let empty = self.games.is_empty();
            let label = if empty { "How to install it" } else { "See all" };
            hints.push(Hint::new(&[Action::Sort], label));
        }
        hints.push(Hint::new(&[Action::Back], "Systems"));
        hints
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::emulators::Emulators;
    use crate::library::FoundGame;

    fn system(id: &str) -> &'static System {
        systems::by_id(id).unwrap()
    }

    /// The Console Page of a System with `n` Games, loaded.
    fn page_of(ctx: &mut Ctx, n: usize) -> ConsolePage {
        let games: Vec<_> = (0..n)
            .map(|i| FoundGame {
                system: "snes",
                rel_path: format!("snes/g{i:03}.sfc"),
                title: format!("Game {i:03}"),
            })
            .collect();
        ctx.library.sync_system("snes", &games, 0).unwrap();
        ctx.revision += 1;
        let mut page = ConsolePage::new(system("snes"), Behind::default());
        page.sync(ctx, Instant::now());
        page
    }

    fn act(page: &mut ConsolePage, ctx: &mut Ctx, action: Action) -> Option<String> {
        match page.handle(Input::Action(action), ctx) {
            Transition::Push(screen) => Some(screen.title().to_owned()),
            _ => None,
        }
    }

    #[test]
    fn empty_hint_names_the_system_and_its_folder_with_a_tilde() {
        let nes = system("nes");
        let home = Path::new("/home/ann");
        assert_eq!(
            empty_hint(nes, Path::new("/home/ann/Games"), Some(home)),
            "Put NES games in ~/Games/nes"
        );
        assert_eq!(
            empty_hint(nes, Path::new("/mnt/games"), Some(home)),
            "Put NES games in /mnt/games/nes"
        );
    }

    /// Measured at 10 a character.
    #[test]
    fn a_long_path_breaks_at_its_slashes_and_keeps_the_last_folder() {
        let lines = |text, max| path_lines(text, 200.0, max, |s| s.chars().count() as f32 * 10.0);
        assert_eq!(
            lines("Put NES games in ~/Games/nes", 3),
            ["Put NES games in", "~/Games/nes"]
        );
        assert_eq!(
            lines("Put NES games in /mnt/big/disk/of/games/nes", 3),
            ["Put NES games in", "/mnt/big/disk/of/", "games/nes"]
        );
        let cut = lines("Put NES games in /mnt/big/disk/of/games/nes", 2);
        assert_eq!(cut.len(), 2);
        assert!(cut[1].ends_with('…'), "{cut:?}");
    }

    #[test]
    fn counts_have_a_label() {
        assert_eq!(count_label(0), "No games");
        assert_eq!(count_label(1), "1 game");
        assert_eq!(count_label(12), "12 games");
    }

    #[test]
    fn a_press_goes_round_the_ends_and_a_held_direction_stops_there() {
        let mut ctx = Ctx::empty();
        let mut page = page_of(&mut ctx, 7);
        act(&mut page, &mut ctx, Action::Left);
        assert_eq!(page.focus, 6);
        act(&mut page, &mut ctx, Action::Right);
        assert_eq!(page.focus, 0);
        ctx.repeat = true;
        act(&mut page, &mut ctx, Action::Left);
        assert_eq!(page.focus, 0);
        for _ in 0..9 {
            act(&mut page, &mut ctx, Action::Right);
        }
        assert_eq!(page.focus, 6);
        act(&mut page, &mut ctx, Action::PageUp);
        assert_eq!(page.focus, 1);
        act(&mut page, &mut ctx, Action::Last);
        assert_eq!(page.focus, 6);
        act(&mut page, &mut ctx, Action::First);
        assert_eq!(page.focus, 0);
    }

    #[test]
    fn a_wheel_notch_goes_on_by_a_game() {
        let mut ctx = Ctx::empty();
        let mut page = page_of(&mut ctx, 3);
        for _ in 0..10 {
            page.handle(Input::Pointer(Pointer::Wheel { dy: -0.1 }), &mut ctx);
        }
        assert_eq!(page.focus, 1);
        page.side_wheel(1.0, 0.0, 0.0, &mut ctx);
        assert_eq!(page.focus, 2);
        page.side_wheel(1.0, 0.0, 0.0, &mut ctx);
        assert_eq!(page.focus, 2, "it stops at the end");
    }

    #[test]
    fn the_buttons_open_the_game_its_options_and_the_grid() {
        let mut ctx = Ctx::empty();
        let mut page = page_of(&mut ctx, 2);
        assert!(act(&mut page, &mut ctx, Action::Confirm).is_some());
        assert!(act(&mut page, &mut ctx, Action::Options).is_some());
        let title = act(&mut page, &mut ctx, Action::Sort);
        assert_eq!(title.as_deref(), Some(system("snes").name));
        let back = page.handle(Input::Action(Action::Back), &mut ctx);
        assert!(matches!(back, Transition::Pop));
    }

    /// The first click goes to a cover, the next one opens it. The covers' places come from the
    /// scene.
    #[test]
    fn clicks_go_to_a_cover_and_open_it() {
        let mut ctx = Ctx::empty();
        let mut page = page_of(&mut ctx, 4);
        let look = |page: &mut ConsolePage, ctx: &Ctx| {
            let frame = page.step_scene(ctx).frame;
            let covers: Vec<u64> = page.games.iter().map(|g| g.id as u64).collect();
            page.hits = behind::covers_at(&frame, &covers);
        };
        look(&mut page, &ctx);
        let click = |x, y| Input::Pointer(Pointer::Click { x, y });
        // The second cover to the right of the handheld.
        let t = page.handle(click(1538.0, 306.0), &mut ctx);
        assert!(matches!(t, Transition::None));
        assert_eq!(page.focus, 2);
        look(&mut page, &ctx);
        let t = page.handle(click(905.0, 400.0), &mut ctx);
        assert!(matches!(t, Transition::Push(_)), "the one on the handheld");
    }

    #[test]
    fn an_order_chosen_in_the_grid_holds_when_it_closes() {
        let mut ctx = Ctx::empty();
        let mut page = page_of(&mut ctx, 3);
        let title = |page: &ConsolePage| page.games[0].title.clone();
        assert_eq!(title(&page), "Game 000");
        act(&mut page, &mut ctx, Action::Sort);
        ctx.library.set_sort_order(SortOrder::ZA).unwrap();
        page.sync(&ctx, Instant::now());
        assert_eq!(title(&page), "Game 002");
        assert_eq!(page.focus, 2, "still on Game 000");
    }

    #[test]
    fn a_system_without_games_only_leads_back() {
        let mut ctx = Ctx::empty();
        let mut page = page_of(&mut ctx, 0);
        for action in [Action::Confirm, Action::Options, Action::Sort, Action::Left] {
            assert_eq!(act(&mut page, &mut ctx, action), None, "{action:?}");
        }
        assert_eq!(page.hints(), [Hint::new(&[Action::Back], "Systems")]);
        assert!(page.step_scene(&ctx).frame.cards.is_empty());
    }

    /// The grid has the notice with the command, also for a System without Games.
    #[test]
    fn a_missing_emulator_leads_to_the_grid() {
        let mut ctx = Ctx::empty();
        ctx.simulate_emulators(Emulators::from_installed([""; 0]));
        let mut page = ConsolePage::new(system("wiiu"), Behind::default());
        let title = act(&mut page, &mut ctx, Action::Sort);
        assert_eq!(title.as_deref(), Some(system("wiiu").name));
        assert_eq!(page.hints()[0], Hint::new(&[Action::Sort], "How to install it"));
    }
}
