//! Home: the Shelves the player switched on, in their order, one at a time (FR-HOME-1 to FR-HOME-5,
//! FR-HOME-7), after `design/panthalassa/32-checker-bay.html`. Behind it is the [`Scene`]: every
//! Shelf is an island, and the shark on it holds the chosen Game.

use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use super::details::{DetailsPage, last_played_label};
use super::game_grid::GameGrid;
use super::options::OptionsMenu;
use crate::artwork::Art;
use crate::ctx::Ctx;
use crate::library::db::{GameRow, SHELF_SIZE, Shelf};
use crate::scene::{Card, Frame, Scene};
use crate::systems;
use crate::ui::anim::Eased;
use crate::ui::bay::{self, NAVY, Palette, STEP, YELLOW, names, words};
use crate::ui::cover::{self, ellipsize, fit_lines};
use crate::ui::gfx::{Align, CoverLook, Gfx, Layer};
use crate::ui::input::{Action, Input, Pointer, glyph_label};
use crate::ui::nav::{Hint, Screen, Transition};
use crate::ui::scroll::Notches;
use crate::ui::text::Weight;
use crate::ui::theme::Colour;
use crate::ui::{Rect, hit};

/// The most Shelves Home shows: the per-Shelf arrays are this long, and only the first
/// `Home::shelves.len()` of each are used.
const SHELVES: usize = Shelf::ALL.len();

/// The names of the Shelves: the first one's top on the 1080 design, a line's height and size.
const NAMES_Y: f32 = 140.0;
const NAME_H: f32 = 54.0;
const NAME_SIZE: f32 = 26.0;
/// How much larger, and further right, the chosen Shelf's name is.
const NAME_GROWS: f32 = 0.06;
const NAME_MOVES: f32 = 12.0;
/// How fast a name takes its place.
const NAME_TAU: f32 = 0.07;

/// The box about the chosen Game: its place on the 1080 design, and the space inside it.
const BOX: Rect = Rect::new(1170.0, 594.0, 690.0, 270.0);
const BOX_LEFT: f32 = 44.0;
const BOX_TOP: f32 = 34.0;
const BOX_BOTTOM: f32 = 32.0;
const BOX_W: f32 = BOX.w - 2.0 * BOX_LEFT;
/// The Display Title's largest size, and the one at which it goes over two lines instead.
const TITLE: u16 = 60;
const TITLE_LEAST: u16 = 40;
/// From one fact in the box to the next.
const FACT_GAP: f32 = 50.0;

/// The number of the card that opens a Shelf's See all: no Game has one so high.
const SEE_ALL: u64 = 1 << 63;

/// How far down everything is that sits in the middle of the 1080 design, on a taller canvas.
fn middle_dy() -> f32 {
    ((crate::ui::h() - crate::ui::H) / 2.0).round()
}

pub fn name(shelf: Shelf) -> &'static str {
    match shelf {
        Shelf::Favorites => "Favorites",
        Shelf::ContinuePlaying => "Continue playing",
        Shelf::RecentlyAdded => "Recently added",
        Shelf::MostPlayed => "Most played",
    }
}

/// "See all" of `shelf` (FR-HOME-3): every Game, starting in the Shelf's order and sortable for this
/// open grid only; on Favorites only the Favorites, in the Shelf's order.
fn see_all(shelf: Shelf) -> GameGrid {
    match shelf.see_all_order() {
        Some(order) => {
            GameGrid::new("All games", Box::new(|library, order| library.all_games(order))).own_sort(order)
        }
        None => GameGrid::new(
            name(shelf),
            Box::new(move |library, _| library.shelf(shelf, None)),
        ),
    }
}

/// What a position on a Shelf holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Item {
    Game(usize),
    SeeAll,
    /// The hint an empty Shelf shows instead of Games.
    Hint,
}

/// The positions on a Shelf of `games` Games: each Game and See all, or the hint.
pub fn item_count(games: usize) -> usize {
    if games == 0 { 1 } else { games + 1 }
}

pub fn item_at(games: usize, col: usize) -> Item {
    match col {
        _ if games == 0 => Item::Hint,
        c if c < games => Item::Game(c),
        _ => Item::SeeAll,
    }
}

/// Which Shelf has focus, and the position each Shelf remembers.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Focus {
    pub shelf: usize,
    pub cols: [usize; SHELVES],
}

impl Focus {
    pub fn col(&self) -> usize {
        self.cols[self.shelf]
    }

    /// Moves one step in `dir` given each shown Shelf's item count. Up and Down go to the
    /// neighbouring Shelf's remembered position. A press of Left on a Shelf's first Game goes round
    /// to its last item, and a press of Right on that item to its first Game (FR-HOME-3); a `repeat`
    /// (the held direction's auto-repeat) stops at either end instead. Returns whether focus moved.
    pub fn step(&mut self, dir: Action, counts: &[usize], repeat: bool) -> bool {
        let before = self.clone();
        match dir {
            Action::Up => self.shelf = self.shelf.saturating_sub(1),
            Action::Down => self.shelf = (self.shelf + 1).min(counts.len() - 1),
            Action::Left if self.col() == 0 && !repeat => self.cols[self.shelf] = counts[self.shelf] - 1,
            Action::Left => self.cols[self.shelf] = self.col().saturating_sub(1),
            Action::Right if self.col() + 1 >= counts[self.shelf] && !repeat => self.cols[self.shelf] = 0,
            Action::Right => self.cols[self.shelf] = self.col() + 1,
            _ => {}
        }
        let s = self.shelf;
        self.cols[s] = self.cols[s].min(counts[s].saturating_sub(1));
        *self != before
    }
}

/// A Shelf's position after its Games were reloaded: the same Game if it is still there, See all
/// if that had focus, else the same position, clamped.
pub fn refocus(old: &[GameRow], col: usize, new: &[GameRow]) -> usize {
    let last = item_count(new.len()) - 1;
    match item_at(old.len(), col) {
        Item::Game(i) => new
            .iter()
            .position(|g| g.id == old[i].id)
            .unwrap_or(col.min(last)),
        Item::SeeAll => last,
        Item::Hint => 0,
    }
}

/// "~/Games" for a Games Root inside the home directory.
pub fn tilde(path: &Path, home: Option<&Path>) -> String {
    match home.and_then(|h| path.strip_prefix(h).ok()) {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    }
}

struct ShelfRow {
    shelf: Shelf,
    games: Vec<GameRow>,
    /// How many Games its "See all" grid shows, beyond the ones on the Shelf.
    total: usize,
}

impl ShelfRow {
    /// The scene's numbers of its covers: its Games, then See all.
    fn covers(&self) -> Vec<u64> {
        let see_all = (!self.games.is_empty()).then_some(SEE_ALL | self.shelf as u64);
        self.games.iter().map(|g| g.id as u64).chain(see_all).collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Target {
    /// A position on the focused Shelf.
    Item(usize),
    /// A Shelf's name.
    Shelf(usize),
}

/// The jolt the box gives when what it shows changes: it starts `from` its place and springs back.
#[derive(Debug, Clone, Copy)]
struct Jolt {
    from: (f32, f32),
    /// In seconds.
    age: f32,
}

impl Jolt {
    const LASTS: f32 = 0.34;
    const REST: Jolt = Jolt {
        from: (0.0, 0.0),
        age: Jolt::LASTS,
    };

    /// How much of `from` is left: 1 at first, a little the other way in the middle, then none.
    fn left(self) -> f32 {
        let k = (self.age / Jolt::LASTS).min(1.0);
        let out = |k: f32| 1.0 - (1.0 - k) * (1.0 - k);
        const TURN: f32 = 0.55;
        const PAST: f32 = -0.16;
        if k < TURN {
            1.0 + (PAST - 1.0) * out(k / TURN)
        } else {
            PAST * (1.0 - out((k - TURN) / (1.0 - TURN)))
        }
    }
}

pub struct Home {
    /// The Shelves shown, in `Ctx::home_shelves`' order as last seen.
    shelves: Vec<ShelfRow>,
    /// The `Ctx::revision` the Shelves were loaded at.
    revision: Option<u64>,
    /// Whether Home's choice of the Shelf it opens on is made or dropped: it waits until a Shelf
    /// shown has Games (a first scan may still be running), and is dropped for good once the player
    /// moves the focus (FR-HOME-8).
    opened: bool,
    focus: Focus,
    /// The wheel's `dy` turned into whole Shelves, and its `dx` into Games: a touchpad sends many
    /// small ones.
    notches: Notches,
    side_notches: Notches,
    /// What is behind Home. Made on the first draw, and anew when Home should stand somewhere at
    /// once, without the shark jumping there.
    scene: Option<Scene>,
    /// When it was last drawn.
    drawn: Option<Instant>,
    /// Whether the end of the Shelf, or of the Shelves, has already jolted the scene in this hold.
    at_the_end: bool,
    /// How chosen each Shelf's name looks, from 0 to 1.
    chosen: [Eased; SHELVES],
    jolt: Jolt,
    /// How far it is evening, 0 to 1, as last drawn.
    evening: f32,
    hits: Vec<(Rect, Target)>,
}

impl Default for Home {
    fn default() -> Self {
        Home::new()
    }
}

impl Home {
    /// The Shelves load from the library on first use, in `Ctx::home_shelves`' order.
    pub fn new() -> Home {
        Home {
            shelves: Shelf::ALL
                .into_iter()
                .map(|shelf| ShelfRow {
                    shelf,
                    games: Vec::new(),
                    total: 0,
                })
                .collect(),
            revision: None,
            opened: false,
            focus: Focus::default(),
            notches: Notches::default(),
            side_notches: Notches::default(),
            scene: None,
            drawn: None,
            at_the_end: false,
            chosen: std::array::from_fn(|_| Eased::new(0.0)),
            jolt: Jolt::REST,
            evening: 0.0,
            hits: Vec::new(),
        }
    }

    /// Follows `ctx`: the Shelves switched on, then their Games.
    fn sync(&mut self, ctx: &Ctx) {
        self.sync_shelves(ctx);
        self.reload_if_changed(ctx);
    }

    /// Follows a change to which Shelves show, made in Settings while Home was below it
    /// (FR-HOME-2): the Shelves are laid out again in their new order, each one still shown keeping
    /// its position. The focused Shelf keeps focus, on the same Game, if it is still shown; else
    /// the first Shelf has it. Home stands on it at once.
    fn sync_shelves(&mut self, ctx: &Ctx) {
        let wanted: Vec<Shelf> = ctx.home_shelves.shown().collect();
        if self.shelves.iter().map(|r| r.shelf).eq(wanted.iter().copied()) {
            return;
        }
        // Before the first load nothing had focus yet: Home starts on its first Shelf.
        let focused = self.revision.map(|_| self.shelves[self.focus.shelf].shelf);
        let mut old: Vec<_> = std::mem::take(&mut self.shelves)
            .into_iter()
            .enumerate()
            .collect();
        let cols = self.focus.cols;
        self.focus = Focus::default();
        for (j, &shelf) in wanted.iter().enumerate() {
            let row = match old.iter().position(|(_, row)| row.shelf == shelf) {
                Some(k) => {
                    let (i, row) = old.swap_remove(k);
                    self.focus.cols[j] = cols[i];
                    row
                }
                None => ShelfRow {
                    shelf,
                    games: Vec::new(),
                    total: 0,
                },
            };
            self.shelves.push(row);
        }
        self.focus.shelf = wanted.iter().position(|&s| Some(s) == focused).unwrap_or(0);
        // Loads the Shelves new to Home, and reloads the others, keeping each one's Game.
        self.revision = None;
        self.hits.clear();
        self.scene = None;
    }

    /// Reloads if `ctx.revision` changed since the last load. The previous frame's hit rects may
    /// point at Games that moved or went, so they are dropped until the next draw.
    fn reload_if_changed(&mut self, ctx: &Ctx) {
        if self.revision == Some(ctx.revision) {
            return;
        }
        self.hits.clear();
        for (i, row) in self.shelves.iter_mut().enumerate() {
            let loaded = ctx.library.shelf(row.shelf, Some(SHELF_SIZE)).and_then(|games| {
                let total = match row.shelf.see_all_order() {
                    Some(_) => ctx.library.game_count()?,
                    None => ctx.library.shelf_count(row.shelf)?,
                };
                Ok((games, total))
            });
            let (games, total) = loaded.unwrap_or_else(|e| {
                eprintln!("panthalassa: {e}");
                (Vec::new(), 0)
            });
            self.focus.cols[i] = refocus(&row.games, self.focus.cols[i], &games);
            row.games = games;
            row.total = total;
        }
        self.revision = Some(ctx.revision);
        if !self.opened && self.shelves.iter().any(|row| !row.games.is_empty()) {
            self.opened = true;
            self.open_on_games();
        }
    }

    /// On the first load with Games, while Favorites and Continue playing are empty or not shown, Home opens
    /// on the first Shelf shown that has Games, so a new player sees their Games at once
    /// (FR-HOME-8). Otherwise, or with no Games at all, it stays on the first Shelf.
    fn open_on_games(&mut self) {
        let played = |row: &ShelfRow| {
            matches!(row.shelf, Shelf::Favorites | Shelf::ContinuePlaying) && !row.games.is_empty()
        };
        if self.shelves.iter().any(played) {
            return;
        }
        if let Some(i) = self.shelves.iter().position(|row| !row.games.is_empty()) {
            self.focus.shelf = i;
            self.scene = None;
        }
    }

    fn counts(&self) -> Vec<usize> {
        self.shelves
            .iter()
            .map(|row| item_count(row.games.len()))
            .collect()
    }

    fn row(&self) -> &ShelfRow {
        &self.shelves[self.focus.shelf]
    }

    /// What has focus.
    fn item(&self) -> Item {
        item_at(self.row().games.len(), self.focus.col())
    }

    /// One step in `dir`; past an end, the scene shows that it doesn't go on.
    fn step(&mut self, dir: Action, repeat: bool) {
        let (x, y) = match dir {
            Action::Left => (-1, 0),
            Action::Right => (1, 0),
            Action::Up => (0, -1),
            _ => (0, 1),
        };
        if !repeat {
            self.at_the_end = false;
        }
        if self.focus.step(dir, &self.counts(), repeat) {
            self.at_the_end = false;
            self.moved(x, y);
        } else if !std::mem::replace(&mut self.at_the_end, true)
            && let Some(scene) = &mut self.scene
        {
            if y == 0 {
                scene.bump(x);
            } else {
                scene.stumble();
            }
        }
    }

    /// The box shows something else, which came from (`x`, `y`).
    fn moved(&mut self, x: i32, y: i32) {
        // The Games arriving later don't move the player any more (FR-HOME-8).
        self.opened = true;
        self.jolt = Jolt {
            from: (x as f32 * 24.0, y as f32 * 30.0),
            age: 0.0,
        };
    }

    /// Gives the target of a click focus; returns whether it already had it.
    fn take(&mut self, target: Target) -> bool {
        let before = self.focus.clone();
        match target {
            Target::Item(c) => {
                let last = self.counts()[self.focus.shelf].saturating_sub(1);
                self.focus.cols[self.focus.shelf] = c.min(last);
            }
            Target::Shelf(s) => self.focus.shelf = s.min(self.shelves.len() - 1),
        }
        if self.focus == before {
            return true;
        }
        let way = |new: usize, old: usize| (new as i32 - old as i32).signum();
        let (x, y) = match target {
            Target::Item(_) => (way(self.focus.col(), before.col()), 0),
            Target::Shelf(_) => (0, way(self.focus.shelf, before.shelf)),
        };
        self.moved(x, y);
        false
    }

    fn confirm(&self, ctx: &mut Ctx) -> Transition {
        match self.item() {
            Item::Game(i) => Transition::Push(Box::new(DetailsPage::new(self.row().games[i].clone(), ctx))),
            Item::SeeAll => Transition::Push(Box::new(see_all(self.row().shelf))),
            Item::Hint => Transition::None,
        }
    }

    /// Y or a right-click on a Game opens its Options Menu (FR-DET-3).
    fn options(&self, ctx: &Ctx) -> Transition {
        match self.item() {
            Item::Game(i) => Transition::Push(Box::new(OptionsMenu::new(self.row().games[i].clone(), ctx))),
            _ => Transition::None,
        }
    }

    /// Moves the scene on to now and to what has focus.
    fn step_scene(&mut self, ctx: &Ctx) -> Frame {
        let covers: Vec<Vec<u64>> = self.shelves.iter().map(ShelfRow::covers).collect();
        let (shelf, cols) = (self.focus.shelf, &self.focus.cols[..covers.len()]);
        let now = Instant::now();
        // No longer than a tenth of a second at once, should the window have been held up.
        let dt = self.drawn.map_or(0.0, |then| (now - then).as_secs_f32().min(0.1));
        self.drawn = Some(now);
        self.jolt.age += if ctx.animate { dt } else { Jolt::LASTS };
        let scene = self.scene.get_or_insert_with(|| {
            let mut scene = Scene::new(covers.clone(), ctx.evening, !ctx.animate);
            scene.settle(shelf, cols);
            for (i, chosen) in self.chosen.iter_mut().enumerate() {
                chosen.jump(if i == shelf { 1.0 } else { 0.0 });
            }
            scene
        });
        scene.set_still(!ctx.animate);
        scene.set_evening(ctx.evening);
        scene.show(&covers, shelf, cols);
        let frame = scene.step(dt);
        self.evening = scene.evening();
        frame
    }

    /// The Game with the scene's `cover`, if it is one's.
    fn game(&self, cover: u64) -> Option<&GameRow> {
        let mut games = self.shelves.iter().flat_map(|row| &row.games);
        games.find(|g| g.id as u64 == cover)
    }

    /// Draws the scene with its covers.
    fn draw_scene(&self, gfx: &mut Gfx<'_>, ctx: &Ctx, frame: &Frame) {
        // The nearest first: Artwork that isn't there yet arrives in this order.
        let arts: Vec<(&Card, Art)> = frame
            .cards
            .iter()
            .rev()
            .map(|card| {
                let art = self.game(card.cover);
                let art = art.map_or(Art::Placeholder, |g| ctx.artwork.cover(&ctx.library, g));
                (card, art)
            })
            .collect();
        if gfx.has_scene() {
            for (card, art) in &arts {
                self.dress(gfx, card.cover, art);
            }
            if gfx.draw_scene(frame) {
                return;
            }
        }
        // Without OpenGL: the covers in their places before a plain sky.
        let sky = |c: [f32; 3]| {
            let [r, g, b] = c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
            Colour { r, g, b, a: 255 }
        };
        gfx.fill_window(sky(frame.tones[1]));
        for (card, art) in arts.iter().rev() {
            let r = place(frame, card);
            gfx.fill_rect(
                r.inset(-5.0),
                if card.border < 0.001 { YELLOW } else { bay::WHITE },
            );
            match (self.game(card.cover), art) {
                (Some(_), Art::Ready(picture)) => gfx.draw_picture(picture, r, 0.0),
                (Some(game), _) => cover::draw(gfx, r, game, art, false, false),
                (None, _) => {
                    gfx.fill_rect(r, YELLOW);
                    let style = words(28, Weight::Bold, NAVY);
                    let base = gfx.baseline(r.y, r.h, style);
                    gfx.text(r.x + r.w / 2.0, base, "See all", style, Align::Centre);
                }
            }
        }
    }

    /// Sees to it that the scene's `cover` shows its Game's Artwork, or a drawn cover until it
    /// arrives and for Games without any (FR-ART-3), or See all.
    fn dress(&self, gfx: &mut Gfx<'_>, cover: u64, art: &Art) {
        if let Art::Ready(picture) = art {
            let picture = Arc::clone(picture);
            gfx.scene_cover(cover, CoverLook::Picture(picture.id), |_| {
                bay::picture_cover(&picture)
            });
            return;
        }
        let (title, tag, colour) = match self.game(cover) {
            Some(game) => {
                let system = systems::by_id(&game.system);
                let colour = Colour::hex(system.map_or(0x5B6477, |s| s.colour));
                (
                    game.title.clone(),
                    system.map_or("", |s| s.short).to_owned(),
                    colour,
                )
            }
            None => {
                let row = self.shelves.iter().find(|r| SEE_ALL | r.shelf as u64 == cover);
                let (title, count) = row.map_or(("", String::new()), |r| see_all_label(r.shelf, r.total));
                (title.to_owned(), count, YELLOW)
            }
        };
        let look = CoverLook::Drawn(format!("{title}\n{tag}\n{colour:?}"));
        gfx.scene_cover(cover, look, |gfx| bay::drawn_cover(gfx, &title, &tag, colour));
    }

    /// Draws the Shelves' names, the chosen one on yellow.
    fn draw_names(&mut self, gfx: &mut Gfx<'_>, ctx: &Ctx, look: Palette) {
        for (i, row) in self.shelves.iter().enumerate() {
            let on = i == self.focus.shelf;
            self.chosen[i].set(if on { 1.0 } else { 0.0 });
            let e = self.chosen[i].step(ctx.animate, NAME_TAU);
            let grown = 1.0 + NAME_GROWS * e;
            let style = words(
                (NAME_SIZE * grown).round() as u16,
                Weight::SemiBold,
                if on { NAVY } else { look.ink },
            );
            let w = gfx.measure(name(row.shelf), style) + 48.0 * grown;
            let y = NAMES_Y + middle_dy() + i as f32 * NAME_H;
            let h = NAME_H * grown;
            let r = Rect::new(bay::MARGIN + NAME_MOVES * e, y + (NAME_H - h) / 2.0, w, h);
            if on {
                bay::panel(gfx, r, STEP, look.ink, YELLOW);
            }
            let base = gfx.baseline(r.y, r.h, style);
            gfx.text(r.x + 22.0 * grown, base, name(row.shelf), style, Align::Left);
            self.hits.push((r, Target::Shelf(i)));
        }
    }

    /// Draws the box about what has focus.
    fn draw_box(&self, gfx: &mut Gfx<'_>, ctx: &Ctx, look: Palette) {
        let left = self.jolt.left();
        let layer = Layer {
            dx: (self.jolt.from.0 * left).round(),
            dy: (self.jolt.from.1 * left).round() + middle_dy(),
            opacity: 1.0,
        };
        gfx.with_layer(layer, |gfx| {
            let row = self.row();
            match self.item() {
                Item::Game(i) => {
                    let game = &row.games[i];
                    let system = systems::by_id(&game.system);
                    let facts = [
                        ("Playtime", playtime(game.playtime_secs)),
                        ("Last played", last_played_label(game.last_played)),
                    ];
                    let system = system.map(|s| (Some(Colour::hex(s.colour)), s.name));
                    fact_box(gfx, look, &game.title, system, &facts);
                }
                Item::SeeAll => {
                    let (title, count) = see_all_label(row.shelf, row.total);
                    let label = row.shelf.see_all_order().map_or("Shelf", |_| "In the order of");
                    let facts = [(label, name(row.shelf).to_owned())];
                    fact_box(gfx, look, title, Some((None, &count)), &facts);
                }
                Item::Hint => self.draw_hint(gfx, ctx, look),
            }
        });
    }

    /// Draws the box of an empty Shelf, which says how to fill it (FR-HOME-5).
    fn draw_hint(&self, gfx: &mut Gfx<'_>, ctx: &Ctx, look: Palette) {
        let title = match self.row().shelf {
            Shelf::Favorites => "No Favorites yet",
            Shelf::ContinuePlaying | Shelf::MostPlayed => "Nothing played yet",
            Shelf::RecentlyAdded => "No Games yet",
        };
        let mut y = box_with_title(gfx, look, title, 80.0) + 18.0;
        const LINE_H: f32 = 40.0;
        let style = words(30, Weight::SemiBold, look.ink);
        let left = BOX.x + BOX_LEFT;
        match self.row().shelf {
            Shelf::Favorites => {
                let base = gfx.baseline(y, LINE_H, style);
                let mut x = left + gfx.text(left, base, "Press ", style, Align::Left);
                let key = glyph_label(Action::Options, ctx.input_kind, ctx.button_style);
                x += bay::key_cap(gfx, x, y + LINE_H / 2.0, key, look);
                gfx.text(x, base, " on a Game to add one", style, Align::Left);
            }
            shelf => {
                let text = match shelf {
                    Shelf::ContinuePlaying => "Games you play show up here".to_owned(),
                    Shelf::RecentlyAdded => format!(
                        "Put Games in their System's folder in {}",
                        tilde(&ctx.games_root, dirs::home_dir().as_deref())
                    ),
                    _ => "Fills up as you play".to_owned(),
                };
                for line in fit_lines(&text, BOX_W, 2, |s| gfx.measure(s, style)) {
                    let base = gfx.baseline(y, LINE_H, style);
                    gfx.text(left, base, &line, style, Align::Left);
                    y += LINE_H;
                }
            }
        }
    }
}

/// Where `card` shows on the canvas.
fn place(frame: &Frame, card: &Card) -> Rect {
    let [x, y, w, h] = frame.place(card, crate::ui::h());
    Rect::new(x, y, w, h)
}

/// A playtime as the box shows it: "14 h 20 min".
fn playtime(secs: u64) -> String {
    match (secs / 3600, secs / 60 % 60) {
        (0, 0) if secs == 0 => "None yet".to_owned(),
        (0, 0) => "Under a minute".to_owned(),
        (0, m) => format!("{m} min"),
        (h, m) => format!("{h} h {m:02} min"),
    }
}

/// `title`'s lines and their size, at most [`TITLE`] large: smaller to fit the box, or over two lines
/// at [`TITLE_LEAST`].
fn title_lines(gfx: &mut Gfx<'_>, title: &str) -> (Vec<String>, u16) {
    let w = gfx.measure(title, names(TITLE, NAVY));
    let size = if w <= BOX_W {
        TITLE
    } else {
        (TITLE as f32 * BOX_W / w).floor() as u16
    };
    if size >= TITLE_LEAST {
        return (vec![title.to_owned()], size);
    }
    let style = names(TITLE_LEAST, NAVY);
    let lines = fit_lines(title, BOX_W, 2, |s| gfx.measure(s, style));
    (lines, TITLE_LEAST)
}

/// Draws the box with `title` at its top and `below` of space under that; returns where the space
/// starts.
fn box_with_title(gfx: &mut Gfx<'_>, look: Palette, title: &str, below: f32) -> f32 {
    let (lines, size) = title_lines(gfx, title);
    let line_h = size as f32 * 1.08;
    let title_h = lines.len() as f32 * line_h;
    let h = (BOX_TOP + title_h + below + BOX_BOTTOM).max(BOX.h);
    bay::panel(gfx, Rect::new(BOX.x, BOX.y, BOX.w, h), STEP, look.ink, look.paper);
    // The corner that points at the shark.
    let (x, y) = (BOX.x - 32.0, BOX.y + 80.0);
    gfx.fill_rect(Rect::new(x, y + 12.0, 12.0, 16.0), look.ink);
    gfx.fill_rect(Rect::new(x + 8.0, y + 8.0, 24.0, 24.0), look.ink);
    gfx.fill_rect(Rect::new(x + 16.0, y + 12.0, 24.0, 16.0), look.paper);
    let style = names(size, look.ink);
    let mut y = BOX.y + BOX_TOP;
    for line in lines {
        let base = gfx.baseline(y, line_h, style);
        gfx.text(BOX.x + BOX_LEFT, base, &line, style, Align::Left);
        y += line_h;
    }
    y
}

/// Draws the box with a title, a line under it, which may have a colour's square before it, and
/// facts next to each other.
fn fact_box(
    gfx: &mut Gfx<'_>,
    look: Palette,
    title: &str,
    line: Option<(Option<Colour>, &str)>,
    facts: &[(&str, String)],
) {
    const LINE_H: f32 = 38.0;
    const LABEL_H: f32 = 29.0;
    let mut y = box_with_title(gfx, look, title, 6.0 + LINE_H + 18.0 + LABEL_H + LINE_H) + 6.0;
    let strong = words(30, Weight::Bold, look.ink);
    let left = BOX.x + BOX_LEFT;
    if let Some((colour, text)) = line {
        let mut x = left;
        if let Some(colour) = colour {
            x += bay::swatch(gfx, x, y + LINE_H / 2.0, colour, look) + 12.0;
        }
        let base = gfx.baseline(y, LINE_H, strong);
        gfx.text(x, base, text, strong, Align::Left);
    }
    y += LINE_H + 18.0;
    let quiet = words(23, Weight::Medium, look.soft);
    let mut x = left;
    for (label, fact) in facts {
        let fact = ellipsize(fact, (left + BOX_W - x).max(0.0), |s| gfx.measure(s, strong));
        let base = gfx.baseline(y, LABEL_H, quiet);
        let label_w = gfx.text(x, base, label, quiet, Align::Left);
        let base = gfx.baseline(y + LABEL_H, LINE_H, strong);
        let fact_w = gfx.text(x, base, &fact, strong, Align::Left);
        x += label_w.max(fact_w) + FACT_GAP;
    }
}

/// What Shelf `shelf`'s See all item reads, given how many Games its grid shows (FR-HOME-3): "All
/// games" where it opens every Game, "See all" on Favorites, each over the count.
fn see_all_label(shelf: Shelf, count: usize) -> (&'static str, String) {
    let title = match shelf.see_all_order() {
        Some(_) => "All games",
        None => "See all",
    };
    let count = if count == 1 {
        "1 game".to_owned()
    } else {
        format!("{count} games")
    };
    (title, count)
}

impl Screen for Home {
    fn title(&self) -> &str {
        "Home"
    }

    fn handle(&mut self, input: Input, ctx: &mut Ctx) -> Transition {
        self.sync(ctx);
        match input {
            Input::Action(Action::Confirm) => self.confirm(ctx),
            Input::Action(Action::Options) => self.options(ctx),
            Input::Action(Action::Sort) if !self.row().games.is_empty() => {
                Transition::Push(Box::new(see_all(self.row().shelf)))
            }
            Input::Action(dir) if dir.is_direction() => {
                self.step(dir, ctx.repeat);
                Transition::None
            }
            // The first click on a cover or a name goes there, the next one opens the Game.
            Input::Pointer(Pointer::Click { x, y }) => match hit(&self.hits, x, y) {
                Some(target) if self.take(target) && matches!(target, Target::Item(_)) => self.confirm(ctx),
                _ => Transition::None,
            },
            Input::Pointer(Pointer::RightClick { x, y }) => match hit(&self.hits, x, y) {
                Some(target @ Target::Item(_)) => {
                    self.take(target);
                    self.options(ctx)
                }
                _ => Transition::None,
            },
            Input::Pointer(Pointer::Wheel { dy }) => {
                let notches = self.notches.turn(dy);
                let dir = if notches > 0 { Action::Up } else { Action::Down };
                for _ in 0..notches.abs() {
                    self.step(dir, true);
                }
                Transition::None
            }
            _ => Transition::None,
        }
    }

    fn draw(&mut self, gfx: &mut Gfx<'_>, ctx: &Ctx) {
        self.sync(ctx);
        let frame = self.step_scene(ctx);
        self.draw_scene(gfx, ctx, &frame);
        let look = Palette::at(self.evening);
        self.hits.clear();
        self.draw_names(gfx, ctx, look);
        self.draw_box(gfx, ctx, look);
        // The nearest cover first, only those of the focused Shelf.
        let covers = self.row().covers();
        for card in frame.cards.iter().rev() {
            if let Some(c) = covers.iter().position(|&cover| cover == card.cover) {
                self.hits.push((place(&frame, card), Target::Item(c)));
            }
        }
    }

    /// Goes along the Shelf, a Game a notch, and stops at its ends (FR-HOME-8).
    fn side_wheel(&mut self, dx: f32, _x: f32, _y: f32, ctx: &mut Ctx) {
        self.sync(ctx);
        let notches = self.side_notches.turn(dx);
        let dir = if notches > 0 { Action::Right } else { Action::Left };
        for _ in 0..notches.abs() {
            self.step(dir, true);
        }
    }

    fn bay(&self) -> Option<Palette> {
        Some(Palette::at(self.evening))
    }

    fn hints(&self) -> Vec<Hint> {
        const SEE_ALL: Hint = Hint::new(&[Action::Sort], "See all");
        match self.item() {
            Item::Game(_) => vec![
                Hint::new(&[Action::Confirm], "Details"),
                Hint::new(&[Action::Options], "Options"),
                SEE_ALL,
            ],
            Item::SeeAll => vec![Hint::new(&[Action::Confirm], "See all")],
            Item::Hint => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::db::{HomeShelves, SortOrder};

    fn row(id: i64) -> GameRow {
        GameRow {
            id,
            system: "snes".into(),
            rel_path: format!("snes/{id}.sfc"),
            title: format!("Game {id}"),
            search_title: format!("Game {id}"),
            date_added: 0,
            last_played: None,
            playtime_secs: 0,
            favorite: false,
            release_date: None,
        }
    }

    fn rows(ids: impl IntoIterator<Item = i64>) -> Vec<GameRow> {
        ids.into_iter().map(row).collect()
    }

    #[test]
    fn see_all_follows_the_games_and_an_empty_shelf_has_only_its_hint() {
        assert_eq!(item_count(5), 6);
        assert_eq!(item_at(5, 4), Item::Game(4));
        assert_eq!(item_at(5, 5), Item::SeeAll);
        assert_eq!(item_count(0), 1);
        assert_eq!(item_at(0, 0), Item::Hint);
    }

    /// Search, Settings and switching the view are in the top bar.
    #[test]
    fn the_hints_are_what_the_buttons_do_with_what_has_focus() {
        let mut home = Home::new();
        assert_eq!(home.hints(), [], "an empty Shelf");
        home.shelves[0].games = rows([1, 2]);
        let see_all = Hint::new(&[Action::Sort], "See all");
        let hints = home.hints();
        assert_eq!(hints[0], Hint::new(&[Action::Confirm], "Details"));
        assert_eq!(hints[1..], [Hint::new(&[Action::Options], "Options"), see_all]);
        home.focus.cols[0] = 2;
        assert_eq!(home.hints(), [Hint::new(&[Action::Confirm], "See all")]);
    }

    #[test]
    fn a_press_of_left_on_the_first_game_goes_round_to_see_all_and_right_on_it_goes_back() {
        let mut f = Focus::default();
        let counts = [3, 1, 21, 1];
        assert!(f.step(Action::Left, &counts, false));
        assert_eq!(f.col(), 2, "See all of a 2-Game Shelf");
        assert!(f.step(Action::Right, &counts, false));
        assert_eq!(f.col(), 0, "a fresh Right on See all wraps to the first Game");
        assert!(f.step(Action::Right, &counts, false));
        assert!(f.step(Action::Left, &counts, false));
        assert_eq!(f.col(), 0);
        f.step(Action::Down, &counts, false);
        assert!(
            !f.step(Action::Left, &counts, false),
            "an empty Shelf's hint stays"
        );
        assert!(!f.step(Action::Right, &counts, false));
        assert!(!f.step(Action::Right, &counts, true));
    }

    #[test]
    fn repeated_right_stops_on_see_all_and_repeated_left_stops_on_the_first_game() {
        let mut f = Focus::default();
        let counts = [4, 1, 1, 1];
        f.step(Action::Right, &counts, false);
        assert!(f.step(Action::Right, &counts, true));
        assert!(f.step(Action::Right, &counts, true));
        assert_eq!(f.col(), 3, "See all of a 3-Game Shelf");
        assert!(!f.step(Action::Right, &counts, true), "a repeat does not wrap");
        assert_eq!(f.col(), 3);
        while f.step(Action::Left, &counts, true) {}
        assert_eq!(f.col(), 0);
        assert!(!f.step(Action::Left, &counts, true), "a repeat does not wrap");
        assert_eq!(f.col(), 0);
    }

    #[test]
    fn a_hold_that_starts_on_see_all_wraps_once_then_walks_back_to_it() {
        let mut f = Focus::default();
        let counts = [4, 1, 1, 1];
        f.cols[0] = 3;
        assert!(f.step(Action::Right, &counts, false));
        assert_eq!(f.col(), 0);
        while f.step(Action::Right, &counts, true) {}
        assert_eq!(f.col(), 3);
        assert!(!f.step(Action::Right, &counts, true));
    }

    /// Left on Recently added's first Game, on Home, reaches its See all.
    #[test]
    fn left_on_a_shelfs_first_game_goes_to_its_see_all() {
        let mut ctx = Ctx::empty();
        let many: Vec<_> = (0..20).map(found).collect();
        ctx.library.sync_system("snes", &many, 0).unwrap();
        let mut home = Home::new();
        home.handle(Input::Pointer(Pointer::Move { x: -1.0, y: -1.0 }), &mut ctx); // initial load
        let recently_added = 2; // Shelf::ALL's index for Shelf::RecentlyAdded
        assert_eq!((home.focus.shelf, home.focus.col()), (recently_added, 0));
        home.handle(Input::Action(Action::Left), &mut ctx);
        assert_eq!(home.focus.col(), 20, "See all, after the 20 Games");
        assert_eq!(home.hints()[0], Hint::new(&[Action::Confirm], "See all"));
    }

    #[test]
    fn see_all_reads_all_games_except_on_favorites_over_the_count() {
        assert_eq!(
            see_all_label(Shelf::Favorites, 5),
            ("See all", "5 games".to_owned())
        );
        for shelf in [Shelf::ContinuePlaying, Shelf::RecentlyAdded, Shelf::MostPlayed] {
            assert_eq!(
                see_all_label(shelf, 23),
                ("All games", "23 games".to_owned()),
                "{shelf:?}"
            );
        }
        assert_eq!(see_all_label(Shelf::RecentlyAdded, 1).1, "1 game");
    }

    #[test]
    fn up_and_down_visit_every_shelf_in_order_including_empty_ones() {
        let mut f = Focus::default();
        let counts = [6, 1, 21, 1];
        assert!(!f.step(Action::Up, &counts, false));
        for shelf in 1..SHELVES {
            assert!(f.step(Action::Down, &counts, false));
            assert_eq!(f.shelf, shelf);
        }
        assert!(!f.step(Action::Down, &counts, false));
        assert_eq!(f.col(), 0, "an empty Shelf's hint");
    }

    #[test]
    fn each_shelf_remembers_its_position() {
        let mut f = Focus::default();
        let counts = [6, 21, 21, 1];
        for _ in 0..4 {
            f.step(Action::Right, &counts, false);
        }
        f.step(Action::Down, &counts, false);
        assert_eq!(f.col(), 0, "a Shelf not visited yet starts at its first Game");
        f.step(Action::Right, &counts, false);
        f.step(Action::Up, &counts, false);
        assert_eq!((f.shelf, f.col()), (0, 4));
        f.step(Action::Down, &counts, false);
        assert_eq!((f.shelf, f.col()), (1, 1));
    }

    #[test]
    fn a_remembered_position_past_a_shrunken_shelf_is_clamped() {
        let mut f = Focus {
            shelf: 0,
            cols: [0, 9, 0, 0],
        };
        f.step(Action::Down, &[3, 4, 1, 1], false);
        assert_eq!(f.col(), 3, "See all of the 3-Game Shelf");
    }

    #[test]
    fn reload_keeps_focus_on_the_same_game() {
        let old = rows(1..=5);
        assert_eq!(refocus(&old, 3, &rows([7, 4, 1])), 1, "Game 4 moved");
        assert_eq!(
            refocus(&old, 2, &rows([7, 4, 1])),
            2,
            "Game 3 is gone: same position"
        );
        assert_eq!(
            refocus(&old, 4, &rows([1, 2])),
            2,
            "Game 5 is gone: clamped to See all"
        );
        assert_eq!(
            refocus(&old, 5, &rows([1, 2, 3, 4, 5, 6])),
            6,
            "See all stays See all"
        );
        assert_eq!(refocus(&old, 3, &[]), 0, "the hint of an emptied Shelf");
        assert_eq!(refocus(&[], 0, &old), 0, "the first Game of a filled Shelf");
    }

    #[test]
    fn games_root_in_home_is_written_with_a_tilde() {
        let home = Path::new("/home/ann");
        assert_eq!(tilde(Path::new("/home/ann/Games"), Some(home)), "~/Games");
        assert_eq!(tilde(Path::new("/home/ann"), Some(home)), "~");
        assert_eq!(tilde(Path::new("/mnt/games"), Some(home)), "/mnt/games");
        assert_eq!(tilde(Path::new("/mnt/games"), None), "/mnt/games");
    }

    use crate::library::FoundGame;

    fn found(n: usize) -> FoundGame {
        FoundGame {
            system: "snes",
            rel_path: format!("snes/g{n:03}.sfc"),
            title: format!("Game {n:03}"),
        }
    }

    #[test]
    fn a_click_that_lands_in_the_reload_frame_is_ignored() {
        let mut ctx = Ctx::empty();
        let many: Vec<_> = (0..20).map(found).collect();
        ctx.library.sync_system("snes", &many, 0).unwrap();
        let mut home = Home::new();
        home.handle(Input::Action(Action::Confirm), &mut ctx); // initial load
        let recently_added = 2; // Shelf::ALL's index for Shelf::RecentlyAdded
        assert_eq!(home.shelves[recently_added].games.len(), 20);

        // Focus Game 10 on the Shelf, and record where a click there would land, as the previous
        // frame's hit rects would.
        home.focus.shelf = recently_added;
        home.focus.cols[recently_added] = 10;
        home.hits = vec![(Rect::new(500.0, 400.0, 50.0, 50.0), Target::Item(10))];

        // The Shelf shrinks to 3 Games, and the pointer moves and clicks where Game 10 used to be,
        // before the next draw. Acting on the stale rect would open See all.
        let shrunk: Vec<_> = (0..3).map(found).collect();
        ctx.library.sync_system("snes", &shrunk, 0).unwrap();
        ctx.revision += 1;
        home.handle(Input::Pointer(Pointer::Move { x: 510.0, y: 410.0 }), &mut ctx);
        let clicked = home.handle(Input::Pointer(Pointer::Click { x: 510.0, y: 410.0 }), &mut ctx);
        assert!(
            matches!(clicked, Transition::None),
            "a stale click must not open See all"
        );

        assert_eq!(
            home.shelves[recently_added].games.len(),
            3,
            "the Shelf did reload"
        );
        assert_eq!(
            home.focus.cols[recently_added], 3,
            "the stale click was ignored; focus stays where the reload's own refocus clamped it"
        );
    }

    #[test]
    fn confirm_or_a_click_on_a_shelf_game_opens_its_details_page() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = Ctx::empty();
        ctx.games_root = dir.path().to_owned();
        // An installed Standalone Emulator's Game, which Confirm used to launch directly.
        let zelda = FoundGame {
            system: "gc",
            rel_path: "gc/Zelda.iso".into(),
            title: "Zelda".into(),
        };
        ctx.library.sync_system("gc", &[zelda], 0).unwrap();
        let mut home = Home::new();
        home.handle(Input::Action(Action::Down), &mut ctx); // initial load
        let recently_added = 2; // Shelf::ALL's index for Shelf::RecentlyAdded
        home.focus.shelf = recently_added;
        assert_eq!(home.hints()[0], Hint::new(&[Action::Confirm], "Details"));

        home.hits = vec![(Rect::new(0.0, 0.0, 50.0, 50.0), Target::Item(0))];
        for input in [
            Input::Action(Action::Confirm),
            Input::Pointer(Pointer::Click { x: 10.0, y: 10.0 }),
        ] {
            let Transition::Push(page) = home.handle(input, &mut ctx) else {
                panic!("{input:?} should open the Details Page");
            };
            assert_eq!(page.title(), "Zelda");
            assert!(page.hints().contains(&Hint::new(&[Action::Options], "Options")));
            assert!(
                ctx.play.is_none() && ctx.launch.is_none(),
                "{input:?} doesn't play"
            );
        }
    }

    #[test]
    fn options_y_or_a_right_click_on_a_shelf_game_opens_its_options_menu() {
        let mut ctx = Ctx::empty();
        let games: Vec<_> = (0..3).map(found).collect();
        ctx.library.sync_system("snes", &games, 0).unwrap();
        let mut home = Home::new();
        home.handle(Input::Action(Action::Down), &mut ctx); // initial load
        let recently_added = 2; // Shelf::ALL's index for Shelf::RecentlyAdded
        home.focus.shelf = recently_added;
        let title = |home: &Home, col: usize| home.shelves[recently_added].games[col].title.clone();
        assert!(home.hints().contains(&Hint::new(&[Action::Options], "Options")));

        let Transition::Push(menu) = home.handle(Input::Action(Action::Options), &mut ctx) else {
            panic!("Y should open the Options Menu");
        };
        assert!(menu.is_modal());
        assert_eq!(menu.title(), title(&home, 0));

        home.hits = vec![(Rect::new(0.0, 0.0, 50.0, 50.0), Target::Item(2))];
        let Transition::Push(menu) =
            home.handle(Input::Pointer(Pointer::RightClick { x: 10.0, y: 10.0 }), &mut ctx)
        else {
            panic!("a right-click should open the Options Menu");
        };
        assert_eq!(menu.title(), title(&home, 2), "for the Game right-clicked");
        assert_eq!(home.focus.col(), 2, "which takes focus");

        home.focus.cols[recently_added] = 3; // See all
        assert!(matches!(
            home.handle(Input::Action(Action::Options), &mut ctx),
            Transition::None
        ));
        assert!(ctx.play.is_none() && ctx.launch.is_none());
    }

    #[test]
    fn hiding_a_game_from_its_options_menu_takes_it_off_every_shelf() {
        let mut ctx = Ctx::empty();
        let games: Vec<_> = (0..3).map(found).collect();
        ctx.library.sync_system("snes", &games, 0).unwrap();
        let mut home = Home::new();
        home.handle(Input::Action(Action::Down), &mut ctx); // initial load
        let recently_added = 2; // Shelf::ALL's index for Shelf::RecentlyAdded
        home.focus.shelf = recently_added;
        let hidden = home.shelves[recently_added].games[0].clone();
        ctx.library.set_favorite(hidden.id, true, 0).unwrap();
        ctx.revision += 1;
        let Transition::Push(mut menu) = home.handle(Input::Action(Action::Options), &mut ctx) else {
            panic!("Y should open the Options Menu");
        };
        // Past Start from power-on, Choose artwork and Rename to Hide (no Save State to load, no
        // save data to delete).
        for _ in 0..4 {
            menu.handle(Input::Action(Action::Down), &mut ctx);
        }
        assert!(matches!(
            menu.handle(Input::Action(Action::Confirm), &mut ctx),
            Transition::Pop
        ));
        home.handle(Input::Action(Action::Left), &mut ctx);
        assert!(
            home.shelves
                .iter()
                .all(|s| s.games.iter().all(|g| g.id != hidden.id)),
            "on no Shelf, Favorites included"
        );
        assert_eq!(home.shelves[recently_added].games.len(), 2);
    }

    /// Four Games on two Systems, so that every order "See all" can show differs from the next one
    /// in the cycle: Alpha and Beta added first, Mega played most, Beta last, Kid never.
    fn library_for_see_all(ctx: &mut Ctx) {
        let game = |system: &'static str, title: &str| FoundGame {
            system,
            rel_path: format!("{system}/{title}.zip"),
            title: title.into(),
        };
        let lib = &mut ctx.library;
        lib.sync_system("snes", &[game("snes", "Alpha"), game("snes", "Beta")], 100)
            .unwrap();
        lib.sync_system("nes", &[game("nes", "Kid"), game("nes", "Mega")], 200)
            .unwrap();
        let id = |lib: &crate::library::db::Library, title: &str| {
            let rows = lib.all_games(SortOrder::AZ).unwrap();
            rows.iter().find(|r| r.title == title).unwrap().id
        };
        lib.record_play(id(lib, "Alpha"), 300, 10).unwrap();
        lib.record_play(id(lib, "Mega"), 400, 90).unwrap();
        lib.record_play(id(lib, "Beta"), 500, 5).unwrap();
    }

    fn ids(ctx: &Ctx, order: SortOrder) -> Vec<i64> {
        ctx.library
            .all_games(order)
            .unwrap()
            .iter()
            .map(|g| g.id)
            .collect()
    }

    #[test]
    fn see_all_opens_every_game_in_its_shelfs_order_and_sorts_it_without_storing_the_order() {
        let mut ctx = Ctx::empty();
        library_for_see_all(&mut ctx);
        ctx.library.set_sort_order(SortOrder::ZA).unwrap(); // as a Console Page left it
        for (shelf, order) in [
            (Shelf::ContinuePlaying, SortOrder::LastPlayed),
            (Shelf::RecentlyAdded, SortOrder::RecentlyAdded),
            (Shelf::MostPlayed, SortOrder::MostPlayed),
        ] {
            let mut grid = see_all(shelf);
            assert_eq!(grid.title(), "All games");
            grid.handle(Input::Action(Action::Left), &mut ctx); // initial load
            assert_eq!(grid.shown_order(), (Some(order), ids(&ctx, order)), "{shelf:?}");
            assert!(grid.hints().contains(&Hint::new(&[Action::Sort], "Sort")));

            // The list of orders opens on the current one: the next is one row down.
            for action in [Action::Sort, Action::Down, Action::Confirm] {
                grid.handle(Input::Action(action), &mut ctx);
            }
            let next = order.next();
            assert_ne!(ids(&ctx, next), ids(&ctx, order), "the orders differ");
            assert_eq!(grid.shown_order(), (Some(next), ids(&ctx, next)), "{shelf:?}");
            assert_eq!(
                ctx.library.sort_order().unwrap(),
                SortOrder::ZA,
                "the stored order is untouched"
            );

            let mut again = see_all(shelf);
            again.handle(Input::Action(Action::Left), &mut ctx);
            assert_eq!(
                again.shown_order().0,
                Some(order),
                "starts in {shelf:?}'s order again"
            );
        }
    }

    #[test]
    fn see_all_on_favorites_shows_only_the_favorites_and_ignores_sort() {
        let mut ctx = Ctx::empty();
        library_for_see_all(&mut ctx);
        let favorites = [ids(&ctx, SortOrder::AZ)[3], ids(&ctx, SortOrder::AZ)[0]]; // Mega, then Alpha
        for (at, id) in favorites.into_iter().enumerate() {
            ctx.library.set_favorite(id, true, at as i64).unwrap();
        }
        let mut grid = see_all(Shelf::Favorites);
        assert_eq!(grid.title(), "Favorites");
        grid.handle(Input::Action(Action::Left), &mut ctx); // initial load
        let shown = grid.shown_order();
        assert_eq!(shown.1, [favorites[1], favorites[0]], "latest Favorite first");
        assert_eq!(shown.0, None);

        grid.handle(Input::Action(Action::Sort), &mut ctx);
        assert_eq!(grid.shown_order(), shown);
        assert!(!grid.hints().contains(&Hint::new(&[Action::Sort], "Sort")));
        assert_eq!(ctx.library.sort_order().unwrap(), SortOrder::AZ);
    }

    #[test]
    fn see_all_counts_the_games_its_grid_shows() {
        let mut ctx = Ctx::empty();
        library_for_see_all(&mut ctx);
        let alpha = ids(&ctx, SortOrder::AZ)[0];
        ctx.library.set_favorite(alpha, true, 0).unwrap();
        let mut home = Home::new();
        home.handle(Input::Action(Action::Left), &mut ctx); // initial load
        let totals: Vec<_> = home.shelves.iter().map(|r| (r.shelf, r.total)).collect();
        assert_eq!(
            totals,
            [
                (Shelf::Favorites, 1),
                (Shelf::ContinuePlaying, 4),
                (Shelf::RecentlyAdded, 4),
                (Shelf::MostPlayed, 4)
            ]
        );

        let continue_playing = 1; // Shelf::ALL's index for Shelf::ContinuePlaying
        home.focus.shelf = continue_playing;
        home.focus.cols[continue_playing] = 3; // See all, after the 3 Games played
        let Transition::Push(mut grid) = home.handle(Input::Action(Action::Confirm), &mut ctx) else {
            panic!("See all should open a grid");
        };
        assert_eq!(grid.title(), "All games");
        for action in [Action::Sort, Action::Down, Action::Confirm] {
            grid.handle(Input::Action(action), &mut ctx);
        }
        assert_eq!(ctx.library.sort_order().unwrap(), SortOrder::AZ, "not stored");
    }

    /// A click on a cover beside the handheld goes to its Game, and the next one opens it; a click
    /// on a Shelf's name goes there.
    #[test]
    fn the_first_click_goes_there_and_the_next_one_opens() {
        let mut ctx = Ctx::empty();
        let mut home = wheel_home(&mut ctx);
        let at = |i: usize| Rect::new(i as f32 * 100.0, 0.0, 50.0, 50.0);
        home.hits = vec![(at(0), Target::Item(3)), (at(1), Target::Shelf(2))];
        let mut click = |home: &mut Home, i: usize| {
            let (x, y) = (i as f32 * 100.0 + 10.0, 10.0);
            home.handle(Input::Pointer(Pointer::Click { x, y }), &mut ctx)
        };
        assert!(matches!(click(&mut home, 0), Transition::None));
        assert_eq!((home.focus.shelf, home.focus.col()), (0, 3));
        assert!(matches!(click(&mut home, 0), Transition::Push(_)));
        for _ in 0..2 {
            assert!(matches!(click(&mut home, 1), Transition::None));
            assert_eq!((home.focus.shelf, home.focus.col()), (2, 0));
        }
        assert!(
            matches!(click(&mut home, 5), Transition::None),
            "beside everything"
        );
    }

    #[test]
    fn x_opens_see_all_of_the_shelf_from_any_of_its_games() {
        let mut ctx = Ctx::empty();
        let mut home = Home::new();
        let x = Input::Action(Action::Sort);
        assert!(matches!(home.handle(x, &mut ctx), Transition::None), "no Games");
        let games: Vec<_> = (0..3).map(found).collect();
        ctx.library.sync_system("snes", &games, 0).unwrap();
        ctx.revision += 1;
        let Transition::Push(grid) = home.handle(x, &mut ctx) else {
            panic!("X should open a grid");
        };
        assert_eq!(grid.title(), "All games");
    }

    #[test]
    fn a_wheel_notch_moves_by_one_shelf_and_stops_at_the_first_and_last() {
        let mut ctx = Ctx::empty();
        let mut home = wheel_home(&mut ctx);
        home.focus.cols[2] = 7;
        let notch = |dy| Input::Pointer(Pointer::Wheel { dy });
        for shelf in [1, 2, 3, 3] {
            home.handle(notch(-1.0), &mut ctx);
            assert_eq!(home.focus.shelf, shelf);
        }
        for shelf in [2, 1, 0, 0] {
            home.handle(notch(1.0), &mut ctx);
            assert_eq!(home.focus.shelf, shelf);
        }
        assert_eq!(home.focus.cols[2], 7, "each Shelf remembers its position");
    }

    /// Home loaded from an empty library, then given 20 Games on each of its four Shelves.
    fn wheel_home(ctx: &mut Ctx) -> Home {
        let mut home = Home::new();
        home.handle(Input::Action(Action::Left), ctx); // initial load
        for row in &mut home.shelves {
            row.games = rows(1..=20);
        }
        assert_eq!(home.shelves.len(), 4);
        home
    }

    /// A touchpad sends many small `dy`: Home moves a whole Shelf for each notch's worth (1.0) of
    /// them, and a turn the other way starts afresh.
    #[test]
    fn a_touchpad_swipe_moves_one_shelf_per_notch_of_small_wheel_steps() {
        let mut ctx = Ctx::empty();
        let swipe_down = Input::Pointer(Pointer::Wheel { dy: -0.1 });
        let swipe_up = Input::Pointer(Pointer::Wheel { dy: 0.1 });
        let mut home = wheel_home(&mut ctx);
        for i in 1..=25 {
            home.handle(swipe_down, &mut ctx);
            assert_eq!(home.focus.shelf, i / 10, "after {i} steps of 0.1");
        }
        for i in 1..=10 {
            home.handle(swipe_up, &mut ctx);
            let shelf = if i < 10 { 2 } else { 1 };
            let why = "the half notch down isn't carried";
            assert_eq!(home.focus.shelf, shelf, "after {i} steps up: {why}");
        }
    }

    #[test]
    fn a_sideways_wheel_goes_along_the_shelf_and_stops_at_its_ends() {
        let mut ctx = Ctx::empty();
        let mut home = wheel_home(&mut ctx);
        home.side_wheel(3.0, 500.0, 500.0, &mut ctx);
        assert_eq!((home.focus.shelf, home.focus.col()), (0, 3));
        home.side_wheel(0.5, 500.0, 500.0, &mut ctx);
        assert_eq!(home.focus.col(), 3, "half a notch");
        home.side_wheel(-9.0, 500.0, 500.0, &mut ctx);
        assert_eq!(home.focus.col(), 0, "no further than the start");
        home.side_wheel(99.0, 500.0, 500.0, &mut ctx);
        assert_eq!(home.focus.col(), 20, "nor than See all");
    }

    /// The scene is told what has focus, and every Shelf's covers end with its own See all.
    #[test]
    fn the_scene_follows_the_focus() {
        let mut ctx = Ctx::empty();
        let mut home = wheel_home(&mut ctx);
        let on_the_handheld = |home: &mut Home, ctx: &Ctx| {
            let frame = home.step_scene(ctx);
            let mut screen = frame.cards.iter().filter(|c| c.border < 0.001);
            screen.next().map(|c| c.cover)
        };
        assert_eq!(on_the_handheld(&mut home, &ctx), Some(1));
        home.handle(Input::Action(Action::Right), &mut ctx);
        assert_eq!(on_the_handheld(&mut home, &ctx), Some(2));
        for action in [Action::Down, Action::Left] {
            home.handle(Input::Action(action), &mut ctx);
        }
        let see_all = SEE_ALL | Shelf::ContinuePlaying as u64;
        assert_eq!(on_the_handheld(&mut home, &ctx), Some(see_all));
        assert_eq!(home.scene.as_ref().map(Scene::shelf), Some(1));
        home.shelves[1].games.clear();
        home.focus.cols[1] = 0;
        assert_eq!(on_the_handheld(&mut home, &ctx), None, "an empty Shelf");
    }

    #[test]
    fn the_box_says_how_long_a_game_was_played() {
        assert_eq!(playtime(0), "None yet");
        assert_eq!(playtime(59), "Under a minute");
        assert_eq!(playtime(20 * 60), "20 min");
        assert_eq!(playtime(14 * 3600 + 5 * 60 + 9), "14 h 05 min");
    }

    #[test]
    fn the_box_jolts_and_comes_to_rest() {
        let left = |age| Jolt { age, ..Jolt::REST }.left();
        assert_eq!(left(0.0), 1.0);
        assert!(left(Jolt::LASTS * 0.55) < -0.15);
        assert_eq!(left(Jolt::LASTS), 0.0);
        assert_eq!(left(9.0), 0.0);
    }

    fn shown(home: &Home) -> Vec<Shelf> {
        home.shelves.iter().map(|row| row.shelf).collect()
    }

    /// With 1, 2 or 3 Shelves switched on, Home shows them in their order, Down visits each, and
    /// every move, by the keys or the wheel, stays on one of them.
    #[test]
    fn with_one_two_or_three_shelves_home_shows_them_in_their_order() {
        use Shelf::{ContinuePlaying, Favorites, MostPlayed, RecentlyAdded};
        let down = Input::Action(Action::Down);
        let up = Input::Action(Action::Up);
        let right = Input::Action(Action::Right);
        let notch_down = Input::Pointer(Pointer::Wheel { dy: -1.0 });
        let notch_up = Input::Pointer(Pointer::Wheel { dy: 1.0 });
        for order in [
            vec![MostPlayed],
            vec![RecentlyAdded, Favorites],
            vec![MostPlayed, ContinuePlaying, RecentlyAdded],
        ] {
            let mut ctx = Ctx::empty();
            ctx.home_shelves = HomeShelves::showing(&order).unwrap();
            let mut home = Home::new();
            home.handle(Input::Action(Action::Left), &mut ctx); // initial load
            assert_eq!(shown(&home), order);
            for row in &mut home.shelves {
                row.games = rows(1..=20);
            }
            let n = order.len();
            let mut visited = vec![home.focus.shelf];
            for _ in 0..4 {
                home.handle(down, &mut ctx);
                if visited.last() != Some(&home.focus.shelf) {
                    visited.push(home.focus.shelf);
                }
            }
            for input in [[right; 4], [up; 4], [notch_down; 4], [notch_up; 4], [down; 4]].concat() {
                home.handle(input, &mut ctx);
                assert!(home.focus.shelf < n);
            }
            assert_eq!(
                visited,
                (0..n).collect::<Vec<_>>(),
                "Down visits each of {n} Shelves"
            );
        }
    }

    /// Home under Settings: once Settings → Home changes the Shelves, Home shows the new ones.
    /// The focused Shelf keeps focus, on the same Game, while it is still shown; when it is no
    /// longer shown, the first Shelf has focus.
    #[test]
    fn a_change_in_settings_shows_the_new_shelves_keeping_the_focused_shelf_if_shown() {
        use Shelf::{ContinuePlaying, Favorites, MostPlayed, RecentlyAdded};
        let mut ctx = Ctx::empty();
        let many: Vec<_> = (0..20).map(found).collect();
        ctx.library.sync_system("snes", &many, 0).unwrap();
        let mut home = Home::new();
        let act = |home: &mut Home, ctx: &mut Ctx, actions: &[Action]| {
            for &action in actions {
                home.handle(Input::Action(action), ctx);
            }
        };
        // Home opens on Recently added, the only Shelf with Games.
        act(&mut home, &mut ctx, &[Action::Right; 5]);
        let recently_added = 2; // Shelf::ALL's index for Shelf::RecentlyAdded
        assert_eq!(home.focus.shelf, recently_added);
        let game = home.shelves[recently_added].games[5].id;

        // Settings over Home: Favorites switched off, then Recently added moved up past it to
        // the top, then Back twice returns to Home.
        let mut settings = crate::screens::settings::Settings::new();
        let mut actions = vec![Action::Down; 5];
        actions.extend([Action::Right, Action::Confirm, Action::Down, Action::Down]);
        actions.extend([Action::Left, Action::Left]);
        for action in actions {
            settings.handle(Input::Action(action), &mut ctx);
        }
        assert!(matches!(
            settings.handle(Input::Action(Action::Back), &mut ctx),
            Transition::None
        ));
        assert!(matches!(
            settings.handle(Input::Action(Action::Back), &mut ctx),
            Transition::Pop
        ));
        let nothing = Input::Pointer(Pointer::Move { x: -1.0, y: -1.0 });
        home.handle(nothing, &mut ctx);
        assert_eq!(shown(&home), [RecentlyAdded, ContinuePlaying, MostPlayed]);
        assert_eq!(home.focus.shelf, 0, "Recently added keeps focus, now first");
        assert_eq!(
            home.shelves[0].games[home.focus.col()].id,
            game,
            "on the same Game"
        );
        assert!(home.scene.is_none(), "at once, without a jump");

        // Down to Most played, the third Shelf, which a change then switches off.
        act(&mut home, &mut ctx, &[Action::Down, Action::Down]);
        assert_eq!(home.focus.shelf, 2);
        ctx.set_home_shelves(HomeShelves::showing(&[Favorites, ContinuePlaying]).unwrap());
        home.handle(nothing, &mut ctx);
        assert_eq!(shown(&home), [Favorites, ContinuePlaying]);
        assert_eq!(
            (home.focus.shelf, home.focus.col()),
            (0, 0),
            "the first Shelf has focus"
        );
    }

    /// Home loaded once from `ctx`, by an input that moves nothing.
    fn opened(ctx: &mut Ctx) -> Home {
        let mut home = Home::new();
        home.handle(Input::Pointer(Pointer::Move { x: -1.0, y: -1.0 }), ctx);
        home
    }

    /// FR-HOME-8: a new player, with no Favorites and nothing played, sees their Games at once.
    #[test]
    fn home_opens_on_the_first_shelf_with_games_while_favorites_and_continue_playing_are_empty() {
        let mut ctx = Ctx::empty();
        let home = opened(&mut ctx);
        assert_eq!(home.focus.shelf, 0, "no Games: the first Shelf");

        let games: Vec<_> = (0..3).map(found).collect();
        ctx.library.sync_system("snes", &games, 0).unwrap();
        let mut home = opened(&mut ctx);
        let recently_added = 2; // Shelf::ALL's index for Shelf::RecentlyAdded
        assert_eq!(home.focus.shelf, recently_added);

        // A later reload, with a Game now a Favorite, leaves the focus where it is.
        home.handle(Input::Action(Action::Right), &mut ctx);
        let first = home.shelves[recently_added].games[0].id;
        ctx.library.set_favorite(first, true, 0).unwrap();
        ctx.revision += 1;
        home.handle(Input::Pointer(Pointer::Move { x: -1.0, y: -1.0 }), &mut ctx);
        assert_eq!(home.shelves[0].games.len(), 1, "reloaded");
        assert_eq!((home.focus.shelf, home.focus.col()), (recently_added, 1));

        let home = opened(&mut ctx);
        assert_eq!(home.focus.shelf, 0, "a Favorite: Favorites");

        // With Favorites and Continue playing not shown, the first Shelf shown with Games.
        let mut ctx = Ctx::empty();
        ctx.library.sync_system("snes", &games, 0).unwrap();
        ctx.home_shelves = HomeShelves::showing(&[Shelf::MostPlayed, Shelf::RecentlyAdded]).unwrap();
        let home = opened(&mut ctx);
        assert_eq!(home.focus.shelf, 1, "Recently added, below Most played");
    }

    /// FR-HOME-8 after First-run Setup: the library scans in the background, so Home first loads
    /// with no Games; when they arrive it still opens on them, unless the player moved meanwhile.
    #[test]
    fn home_opens_on_games_that_arrive_after_it_loaded_empty_unless_the_player_moved() {
        let games: Vec<_> = (0..3).map(found).collect();
        let recently_added = 2; // Shelf::ALL's index for Shelf::RecentlyAdded
        let nothing = Input::Pointer(Pointer::Move { x: -1.0, y: -1.0 });

        let mut ctx = Ctx::empty();
        let mut home = opened(&mut ctx);
        home.step_scene(&ctx);
        assert_eq!(home.focus.shelf, 0, "no Games yet: the first Shelf");
        ctx.library.sync_system("snes", &games, 0).unwrap();
        ctx.revision += 1;
        home.handle(nothing, &mut ctx);
        assert_eq!(home.focus.shelf, recently_added);
        assert!(home.scene.is_none(), "at once, without a jump");

        let mut ctx = Ctx::empty();
        let mut home = opened(&mut ctx);
        home.handle(Input::Action(Action::Down), &mut ctx);
        assert_eq!(home.focus.shelf, 1, "the player moved before the Games came");
        ctx.library.sync_system("snes", &games, 0).unwrap();
        ctx.revision += 1;
        home.handle(nothing, &mut ctx);
        assert_eq!(home.shelves[recently_added].games.len(), 3, "reloaded");
        assert_eq!(home.focus.shelf, 1, "no jump");
    }
}
