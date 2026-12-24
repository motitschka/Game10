//! What Home, the Carousel, a Console Page and a Details Page share in the Checker Bay look: the [`Scene`] behind
//! them, in which the shark goes from one to the other, the covers in it, and the box about what is
//! chosen.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use super::details::last_played_label;
use super::flat::{self, Flat};
use crate::artwork::{Art, Picture};
use crate::ctx::Ctx;
use crate::library::db::{GameRow, Shelf};
use crate::scene::math::smooth;
use crate::scene::{Card, Frame, Scene, Seat};
use crate::systems;
use crate::ui::Rect;
use crate::ui::anim::lerp;
use crate::ui::bay::{self, NAVY, Palette, STEP, YELLOW, names, words};
use crate::ui::cover::{self, ellipsize, fit_lines};
use crate::ui::desk;
use crate::ui::gfx::{Align, CoverLook, Gfx, Layer};
use crate::ui::lcd::{GREEN, Lcd, Paused};
use crate::ui::text::Weight;
use crate::ui::text_entry::{self, FIELD_H, TextEntry, mask};
use crate::ui::theme::Colour;

/// The box about the chosen Game: its place on the 1080 design, and the space inside it.
pub const BOX: Rect = Rect::new(1170.0, 594.0, 690.0, 270.0);
pub const BOX_LEFT: f32 = 44.0;
const BOX_TOP: f32 = 34.0;
const BOX_BOTTOM: f32 = 32.0;
pub const BOX_W: f32 = BOX.w - 2.0 * BOX_LEFT;
/// The Display Title's largest size, and the one at which it goes over two lines instead.
const TITLE: u16 = 60;
const TITLE_LEAST: u16 = 40;
/// From one fact in the box to the next.
const FACT_GAP: f32 = 50.0;

/// How far down everything is that sits in the middle of the 1080 design, on a taller canvas.
pub fn middle_dy() -> f32 {
    ((crate::ui::h() - crate::ui::H) / 2.0).round()
}

/// The screens that share the scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Home,
    Systems,
    Console,
    Details,
    /// A list or a grid at the left, with the shark beside it.
    Desk,
    /// The Pause Menu over a running Game, with the shark asleep.
    Paused,
    /// The same, with the shark awake: the Game goes on.
    Resumed,
}

/// The scene behind the menus; a clone is the same one.
#[derive(Clone, Default)]
pub struct Behind(Rc<RefCell<State>>);

#[derive(Default)]
struct State {
    /// Made when it is first shown, and anew after [`Behind::forget`].
    scene: Option<Scene>,
    /// When it was last drawn, on which screen, and for how many seconds that one has shown.
    drawn: Option<Instant>,
    page: Option<Page>,
    since: f32,
    /// What the handheld shows at the desk.
    lcd: Option<Lcd>,
    /// The handheld's own picture for the Minimal design, and what it shows.
    lcd_picture: Option<(String, Picture)>,
    /// Where everything lies in the Minimal design.
    flat: Flat,
    /// Whether a panel lies over the right of the picture.
    covered: bool,
    look: Option<Palette>,
    /// How much of the words there is, from 0 to 1.
    words: f32,
    /// The opening of the next new scene.
    opening: Plan,
    /// For how many seconds a Game has been starting, whose words go away for it.
    leaves: Option<f32>,
    /// For how many seconds the bars have shown since the opening let them.
    bars: f32,
}

/// Whether a new scene starts with the opening.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
enum Plan {
    #[default]
    None,
    /// It starts this many seconds into it.
    Play(f32),
    /// It stands still once the name and the credit are there, for a screenshot.
    Hold,
}

/// How much there still is of words that have been going away for `leaves` seconds.
fn left(leaves: Option<f32>) -> f32 {
    const TAKE: f32 = 0.14;
    leaves.map_or(1.0, |t| 1.0 - (t / TAKE).min(1.0))
}

/// A screen's picture of the scene.
pub struct Moment {
    pub frame: Frame,
    pub look: Palette,
    /// The time since the last picture, in seconds.
    pub dt: f32,
    /// What the screen writes over the scene comes in while the shark is on its way.
    pub words: Layer,
    /// Whether a panel lies over the right of the picture: what a screen says there isn't drawn.
    pub covered: bool,
}

impl Behind {
    /// Moves the scene on to now, on `page`. `show` tells it what to show; `make` makes it when there
    /// is none yet, and it is then at rest there.
    pub fn step(
        &self,
        ctx: &Ctx,
        page: Page,
        make: impl FnOnce() -> Scene,
        show: impl FnOnce(&mut Scene),
    ) -> Moment {
        const WORDS_WAIT: f32 = 0.12;
        const WORDS_TAKE: f32 = 0.3;
        const WORDS_RISE: f32 = 32.0;
        /// In seconds.
        const HELD_AT: f32 = 2.6;
        let state = &mut *self.0.borrow_mut();
        let now = Instant::now();
        // No longer than a tenth of a second at once, should the window have been held up.
        let dt = state
            .drawn
            .map_or(0.0, |then| (now - then).as_secs_f32().min(0.1));
        state.drawn = Some(now);
        let opens = page == Page::Paused && state.page != Some(page);
        // Nobody has seen the scene while the Game ran.
        let dt = if opens { 0.0 } else { dt };
        let is_new = state.scene.is_none();
        let scene = state.scene.get_or_insert_with(make);
        let held = state.opening == Plan::Hold;
        // The Minimal design moves things in its own way.
        scene.set_still((!ctx.animate || ctx.plain) && !held);
        scene.set_evening(ctx.evening);
        show(scene);
        scene.sleep(page == Page::Paused);
        if opens {
            scene.rest();
            state.since = 0.0;
        } else if is_new {
            scene.rest();
            state.since = f32::INFINITY;
        } else if state.page != Some(page) {
            state.since = 0.0;
        }
        state.page = Some(page);
        match state.opening {
            Plan::Play(seconds) => {
                scene.open_at(seconds);
                state.opening = Plan::None;
            }
            Plan::Hold if is_new => scene.open_at(HELD_AT),
            _ => {}
        }
        let dt = if held { 0.0 } else { dt };
        state.since += if ctx.animate { dt } else { f32::INFINITY };
        state.bars += dt;
        if let Some(leaves) = &mut state.leaves {
            *leaves += dt;
        }
        if scene.is_opening() {
            (state.since, state.bars) = (0.0, 0.0);
        } else if is_new {
            state.bars = f32::INFINITY;
        }
        let look = Palette::at(scene.evening());
        state.look = Some(look);
        let come = ((state.since - WORDS_WAIT) / WORDS_TAKE).clamp(0.0, 1.0);
        state.words = come * left(state.leaves);
        let mut frame = scene.step(dt);
        if ctx.plain {
            if opens || is_new {
                state.flat = Flat::default();
            }
            state.flat.lay(&mut frame, &scene.subject(), !ctx.animate, dt);
        }
        Moment {
            frame,
            look,
            dt,
            covered: state.covered,
            words: Layer {
                dx: 0.0,
                dy: lerp(WORDS_RISE, 0.0, 1.0 - (1.0 - come).powi(3)),
                opacity: state.words,
            },
        }
    }

    /// Moves the scene on to now, with the shark beside a list or a grid: `shown` on its handheld, and
    /// its eyes on what is chosen there, whose middle is at `at` on the canvas.
    pub fn desk(&self, ctx: &Ctx, shown: &Shown<'_>, at: (f32, f32)) -> Moment {
        let is_new = match shown {
            Shown::Game(_) => self.0.borrow_mut().lcd.take().is_some(),
            Shown::Lcd(lcd) => {
                let was = &mut self.0.borrow_mut().lcd;
                let is_new = was.as_ref().is_some_and(|was| !lcd.goes_on_from(was));
                *was = Some(lcd.clone());
                is_new
            }
        };
        self.step(
            ctx,
            Page::Desk,
            // Home's islands without any covers, for the shark to stand on.
            || Scene::new(vec![Vec::new(); Shelf::ALL.len()], ctx.evening, !ctx.animate),
            |scene| {
                scene.show_desk(shown.cover());
                scene.watch(at.0 / crate::ui::W, at.1 / crate::ui::h());
                if is_new && matches!(shown, Shown::Lcd(_)) {
                    scene.nudge();
                }
            },
        )
    }

    /// Moves the scene on to now, with the shark asleep beside the handheld that shows `lcd`.
    /// It wakes up once the Game goes on, `resumes`.
    pub fn paused(&self, ctx: &Ctx, resumes: bool) -> Moment {
        let seat = self.seat().unwrap_or(Seat::Shelf(0));
        self.step(
            ctx,
            if resumes { Page::Resumed } else { Page::Paused },
            || Scene::new(vec![vec![LCD]], ctx.evening, !ctx.animate),
            |scene| scene.show_details(seat, LCD),
        )
    }

    /// Nothing of the scene shows: a Game plays.
    pub fn hide(&self) {
        let mut state = self.0.borrow_mut();
        state.page = None;
        // A message over the Game has all of its words.
        state.words = 1.0;
    }

    /// How much of what the screen writes there is, from 0 to 1.
    pub fn words(&self) -> f32 {
        self.0.borrow().words
    }

    /// A Game starts: the shark throws the handheld at the player, and the words go away.
    pub fn throw(&self) {
        self.with(Scene::throw);
        self.0.borrow_mut().leaves = Some(0.0);
    }

    /// The Game doesn't start after all: the handheld flies back, and the words come in again.
    pub fn catch(&self) {
        self.with(Scene::catch);
        let mut state = self.0.borrow_mut();
        if state.leaves.take().is_some() {
            (state.since, state.bars) = (0.0, 0.0);
        }
    }

    /// Everything is where it belongs again, behind the Game that has started.
    pub fn settle(&self) {
        self.catch();
        self.with(Scene::rest);
        let mut state = self.0.borrow_mut();
        (state.since, state.bars) = (f32::INFINITY, f32::INFINITY);
    }

    /// The next new scene starts with the opening, unless Reduced motion is on.
    pub fn open(&self) {
        self.0.borrow_mut().opening = Plan::Play(0.0);
    }

    /// The next new scene is a still picture of the opening.
    pub fn hold_opening(&self) {
        self.0.borrow_mut().opening = Plan::Hold;
    }

    /// Whether the opening shows, in place of the screen and its bars.
    pub fn is_opening(&self) -> bool {
        let scene = &self.0.borrow().scene;
        scene.as_ref().is_some_and(Scene::is_opening)
    }

    /// Ends the opening at once.
    pub fn skip_opening(&self) {
        self.with(Scene::skip_opening);
    }

    /// How the top bar comes in after the opening, which hides it; the hint bar comes in the other
    /// way round.
    pub fn bars(&self) -> Layer {
        const TAKE: f32 = 0.4;
        const WAY: f32 = 60.0;
        let state = self.0.borrow();
        let come = if state.scene.is_some() {
            (state.bars / TAKE).clamp(0.0, 1.0)
        } else {
            1.0
        };
        Layer {
            dx: 0.0,
            dy: -WAY * (1.0 - come).powi(3),
            opacity: come * left(state.leaves),
        }
    }

    /// Draws who made it under the app's name in the opening.
    pub fn draw_credit(&self, gfx: &mut Gfx<'_>) {
        const RIGHT: f32 = 1710.0;
        const TOP: f32 = 440.0;
        const RISE: f32 = 32.0;
        const TAKE: f32 = 0.3;
        let (opacity, age) = self.with(|scene| scene.credit()).unwrap_or_default();
        if opacity == 0.0 {
            return;
        }
        let layer = Layer {
            dx: 0.0,
            dy: RISE * (1.0 - (age / TAKE).min(1.0)).powi(3) + middle_dy(),
            opacity,
        };
        let ink = self.look().ink;
        gfx.with_layer(layer, |gfx| {
            let style = names(50, ink);
            let base = gfx.baseline(TOP, 55.0, style);
            gfx.text(RIGHT, base, "by redshark", style, Align::Right);
            let style = words(28, Weight::SemiBold, ink);
            let base = gfx.baseline(TOP + 55.0, 35.0, style);
            gfx.text(RIGHT, base, "github.com/motitschka", style, Align::Right);
        });
    }

    /// The colours of what is over the scene, as of its last picture.
    pub fn look(&self) -> Palette {
        self.0.borrow().look.unwrap_or(Palette::at(0.0))
    }

    /// Draws `lcd` flat in `r`, painted anew only when it shows something else.
    fn draw_flat(&self, gfx: &mut Gfx<'_>, lcd: &Lcd, r: Rect) {
        let ground = bay::pale(self.look());
        let shows = format!("{lcd:?} on {ground:?}");
        let flat = &mut self.0.borrow_mut().lcd_picture;
        if flat.as_ref().is_none_or(|(was, _)| *was != shows) {
            let ((w, h), rgba) = lcd.paint(gfx, ground);
            *flat = Some((shows, Picture::new(w, h, rgba)));
        }
        if let Some((_, picture)) = flat {
            gfx.draw_builtin_picture(picture, r);
        }
    }

    /// Whether the shark is beside a list or a grid.
    pub fn is_desk(&self) -> bool {
        self.0.borrow().page == Some(Page::Desk)
    }

    /// Whether the chosen System is still on its way to where it is shown.
    pub fn is_moving(&self) -> bool {
        let state = self.0.borrow();
        state.scene.as_ref().is_some_and(Scene::is_moving) || state.flat.is_moving()
    }

    /// From now on a panel lies over the right of the picture, or none does.
    pub fn set_covered(&self, covered: bool) {
        self.0.borrow_mut().covered = covered;
    }

    /// Where the shark is, for a page that it goes on to from here.
    pub fn seat(&self) -> Option<Seat> {
        self.0.borrow().scene.as_ref().map(Scene::seat)
    }

    /// The next screen stands where it is at once, without the shark jumping there.
    ///
    /// An opening goes on there.
    pub fn forget(&self) {
        let mut state = self.0.borrow_mut();
        if let Some(seconds) = state.scene.take().and_then(|scene| scene.opened()) {
            state.opening = Plan::Play(seconds);
        }
    }

    /// Does `act` to the scene, if there is one.
    pub fn with<T>(&self, act: impl FnOnce(&mut Scene) -> T) -> Option<T> {
        self.0.borrow_mut().scene.as_mut().map(act)
    }
}

/// What the handheld shows beside a list or a grid.
pub enum Shown<'a> {
    Game(&'a GameRow),
    Lcd(Lcd),
}

impl Shown<'_> {
    fn cover(&self) -> u64 {
        match self {
            Shown::Game(game) => game.id as u64,
            Shown::Lcd(_) => LCD,
        }
    }
}

/// The number of the cover that is the handheld's own picture.
const LCD: u64 = 1 << 62;

/// Draws the scene of [`Behind::paused`] with `lcd` on the handheld.
pub fn draw_paused(gfx: &mut Gfx<'_>, ctx: &Ctx, frame: &Frame, lcd: &Lcd) {
    draw_scene(gfx, ctx, frame, |cover| (cover == LCD).then_some(Face::Lcd(lcd)));
}

/// How long a paused Game's picture takes from the window onto the handheld's screen, in seconds.
pub const FOLDS_FOR: f32 = 0.42;

/// A running Game's picture between the window and the handheld's screen, where it waits while paused.
#[derive(Debug, Clone)]
pub struct Fold {
    pub paused: Paused,
    /// The part of the Game's frame that the handheld shows, in fractions of it.
    pub whole: Rect,
    /// Parts of the frame, and where the window shows each, in window pixels.
    pub parts: Vec<(Rect, Rect)>,
}

impl Fold {
    /// How long it takes from one to the other, in seconds.
    pub const LASTS: f32 = 0.42;

    /// Draws the picture `folded` seconds on its way to the handheld, over the scene `frame` of
    /// [`draw_paused`].
    pub fn draw(&self, gfx: &mut Gfx<'_>, frame: &Frame, folded: f32) {
        let Some(card) = frame.cards.iter().find(|card| card.cover == LCD) else {
            return;
        };
        let k = smooth(0.0, Fold::LASTS, folded);
        let black = Layer {
            opacity: 1.0 - (k / 0.4).min(1.0),
            ..Layer::NONE
        };
        gfx.with_layer(black, |gfx| gfx.fill_window(Colour::hex(0x000000)));
        let screen = self.paused.place();
        let whole = self.whole;
        let parts: Vec<_> = self
            .parts
            .iter()
            .map(|&(part, from)| {
                let to = corners(part).map(|(x, y)| {
                    let x = screen.x + (x - whole.x) / whole.w * screen.w;
                    let y = screen.y + (y - whole.y) / whole.h * screen.h;
                    gfx.to_window(frame.on_card(card, x, y, crate::ui::h()))
                });
                let from = corners(from);
                let now = |i: usize| (lerp(from[i].0, to[i].0, k), lerp(from[i].1, to[i].1, k));
                (part, std::array::from_fn(now))
            })
            .collect();
        gfx.draw_game_corners(&parts);
    }
}

/// The corners of `r`, from the top left one clockwise.
fn corners(r: Rect) -> [(f32, f32); 4] {
    let (x, y) = (r.x + r.w, r.y + r.h);
    [(r.x, r.y), (x, r.y), (x, y), (r.x, y)]
}

/// Draws the scene of [`Behind::desk`].
pub fn draw_desk(gfx: &mut Gfx<'_>, ctx: &Ctx, frame: &Frame, shown: &Shown<'_>) {
    draw_scene(gfx, ctx, frame, |cover| match shown {
        Shown::Game(game) if cover == game.id as u64 => Some(Face::Game(game)),
        Shown::Lcd(lcd) if cover == LCD => Some(Face::Lcd(lcd)),
        _ => None,
    });
}

/// A picture in which something is typed.
pub struct Typing<'a> {
    pub title: &'a str,
    pub shown: Shown<'a>,
    /// What the empty field says.
    pub placeholder: &'a str,
    /// What is typed shows as dots.
    pub masked: bool,
    /// Under the field, at the left and at the right.
    pub line: &'a str,
    pub count: &'a str,
    /// Why what was typed can't be taken, in place of the line.
    pub error: Option<&'a str>,
}

/// Draws the scene with the shark beside a heading, `entry`'s field and its keyboard.
pub fn draw_typing(gfx: &mut Gfx<'_>, ctx: &Ctx, entry: &mut TextEntry, typing: &Typing<'_>) {
    const LINE_H: f32 = 36.0;
    let at = (desk::LEFT + desk::WIDTH / 2.0, desk::TOP + 160.0);
    let moment = ctx.behind.desk(ctx, &typing.shown, at);
    draw_desk(gfx, ctx, &moment.frame, &typing.shown);
    let look = moment.look;
    gfx.with_layer(moment.words, |gfx| {
        let y = desk::heading(gfx, look, typing.title, desk::WIDTH);
        let field = Rect::new(desk::LEFT, y + 8.0, desk::WIDTH, FIELD_H);
        if typing.masked {
            let dots = mask(entry.text());
            text_entry::draw_field(gfx, field, look, typing.placeholder, &dots, true);
        } else {
            entry.draw_field(gfx, field, look, typing.placeholder);
        }
        let y = field.y + field.h + 14.0;
        if let Some(error) = typing.error {
            desk::note(gfx, Rect { y, ..field }, desk::CHOSEN, error);
        } else {
            let style = words(26, Weight::SemiBold, look.ink);
            let base = gfx.baseline(y, LINE_H, style);
            let w = gfx.text(field.x + field.w, base, typing.count, style, Align::Right);
            let room = field.w - w - if w > 0.0 { 40.0 } else { 0.0 };
            let line = ellipsize(typing.line, room, |s| gfx.measure(s, style));
            gfx.text(field.x, base, &line, style, Align::Left);
        }
        entry.draw_keyboard(gfx, look);
    });
}

/// What a cover in the scene shows.
pub enum Face<'a> {
    Game(&'a GameRow),
    /// A title over a line below it, for a card that isn't a Game's.
    Title(&'a str, String),
    /// The handheld's own picture.
    Lcd(&'a Lcd),
}

/// Draws the scene with its covers, whose numbers `face` knows; the ones it doesn't know are on their
/// way out with what they showed.
pub fn draw_scene<'a>(gfx: &mut Gfx<'_>, ctx: &Ctx, frame: &Frame, face: impl Fn(u64) -> Option<Face<'a>>) {
    // The nearest first: Artwork that isn't there yet arrives in this order.
    let arts: Vec<(&Card, Face, Art)> = frame
        .cards
        .iter()
        .rev()
        .filter_map(|card| {
            let face = face(card.cover)?;
            let art = match &face {
                Face::Game(game) => ctx.artwork.cover(&ctx.library, game),
                Face::Title(..) | Face::Lcd(_) => Art::Placeholder,
            };
            Some((card, face, art))
        })
        .collect();
    if !ctx.plain {
        for (card, face, art) in &arts {
            dress(gfx, card.cover, face, art);
        }
        if gfx.draw_scene(frame) {
            return;
        }
    }
    let look = ctx.behind.look();
    gfx.fill_window(bay::ground(look));
    for near in &frame.near {
        draw_tile(gfx, ctx, look, near.system, around(frame, near.middle));
    }
    for (card, face, art) in arts.iter().rev() {
        let r = place(frame, card);
        match (face, art) {
            (Face::Game(_), Art::Ready(picture)) => gfx.draw_picture(picture, r, 0.0),
            (Face::Game(game), _) => cover::draw_bay(gfx, r, game, art),
            (Face::Lcd(lcd), _) => ctx.behind.draw_flat(gfx, lcd, r),
            (Face::Title(title, line), _) => {
                gfx.fill_rect(r, YELLOW);
                let size = r.w / 240.0;
                let big = names((32.0 * size) as u16, NAVY);
                let small = words((22.0 * size) as u16, Weight::SemiBold, NAVY);
                let (x, y) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
                gfx.text(x, y, title, big, Align::Centre);
                gfx.text(x, y + 36.0 * size, line, small, Align::Centre);
            }
        }
    }
}

/// Draws the `system`-th System's tile over `r`, pale if it has no Games.
fn draw_tile(gfx: &mut Gfx<'_>, ctx: &Ctx, look: Palette, system: usize, r: Rect) {
    const PALE: f32 = 0.3;
    let is_empty = ctx.behind.with(|scene| scene.is_empty(system)) == Some(true);
    let system = &systems::SYSTEMS[system];
    let colour = Colour::hex(system.colour);
    let (fill, ink) = if is_empty {
        (bay::ground(look).mix(colour, PALE), look.ink)
    } else {
        (colour, bay::WHITE)
    };
    gfx.fill_round_rect(r, 16.0, fill);
    let wide = gfx.measure(system.short, names(100, ink)).max(1.0);
    let size = (r.w * 0.76 / wide * 100.0).min(r.w * 0.26);
    let style = names(size as u16, ink);
    let base = gfx.baseline(r.y, r.h, style);
    gfx.text(r.x + r.w / 2.0, base, system.short, style, Align::Centre);
}

/// How far what is under the covers after the chosen one is from [`BOX`] in the design that is shown.
pub fn box_dx(ctx: &Ctx) -> f32 {
    if ctx.plain { flat::AFTER - BOX.x } else { 0.0 }
}

/// Sees to it that the scene's `cover` shows its Game's Artwork, or a drawn cover until it arrives
/// and for Games without any (FR-ART-3), or its title.
fn dress(gfx: &mut Gfx<'_>, cover: u64, face: &Face, art: &Art) {
    if let Art::Ready(picture) = art {
        let picture = Arc::clone(picture);
        gfx.scene_cover(cover, CoverLook::Picture(picture.id), |_| {
            bay::picture_cover(&picture)
        });
        return;
    }
    let (title, tag, colour) = match face {
        Face::Lcd(lcd) => {
            let look = CoverLook::Drawn(format!("{lcd:?}"));
            return gfx.scene_cover(cover, look, |gfx| lcd.paint(gfx, GREEN));
        }
        Face::Game(game) => {
            let system = systems::by_id(&game.system);
            let colour = Colour::hex(system.map_or(0x5B6477, |s| s.colour));
            (game.title.as_str(), system.map_or("", |s| s.short), colour)
        }
        Face::Title(title, line) => (*title, line.as_str(), YELLOW),
    };
    let look = CoverLook::Drawn(format!("{title}\n{tag}\n{colour:?}"));
    gfx.scene_cover(cover, look, |gfx| bay::drawn_cover(gfx, title, tag, colour));
}

/// The jolt the box gives when what it shows changes: it starts `from` its place and springs back.
#[derive(Debug, Clone, Copy)]
pub struct Jolt {
    pub from: (f32, f32),
    /// In seconds.
    pub age: f32,
}

impl Jolt {
    pub const LASTS: f32 = 0.34;
    pub const REST: Jolt = Jolt {
        from: (0.0, 0.0),
        age: Jolt::LASTS,
    };

    /// What came from (`x`, `y`), a step each: -1, 0 or 1.
    pub fn from(x: i32, y: i32) -> Jolt {
        Jolt {
            from: (x as f32 * 24.0, y as f32 * 30.0),
            age: 0.0,
        }
    }

    /// Moves on by `dt` seconds.
    pub fn step(&mut self, ctx: &Ctx, dt: f32) {
        self.age += if ctx.animate { dt } else { Jolt::LASTS };
    }

    /// Where what jolts is now, from its place.
    pub fn layer(self, dy: f32) -> Layer {
        let left = self.left();
        Layer {
            dx: (self.from.0 * left).round(),
            dy: (self.from.1 * left).round() + dy,
            opacity: 1.0,
        }
    }

    /// How much of `from` is left: 1 at first, a little the other way in the middle, then none.
    pub fn left(self) -> f32 {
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

/// `text` in at most `max` lines no wider than `width`. A path that is wider than a line starts on its
/// own and is broken after slashes, so that it keeps its last folder.
pub fn path_lines(text: &str, width: f32, max: usize, mut measure: impl FnMut(&str) -> f32) -> Vec<String> {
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

/// Where `card` shows on the canvas.
pub fn place(frame: &Frame, card: &Card) -> Rect {
    let [x, y, w, h] = frame.place(card, crate::ui::h());
    Rect::new(x, y, w, h)
}

/// How far round an islet's middle it is clicked, in the scene's lengths.
pub const ISLET: f32 = 1.9;

/// A square on the canvas round the islet whose middle is at `middle`.
pub fn around(frame: &Frame, middle: [f32; 3]) -> Rect {
    let [x, y, size] = frame.spot(middle, crate::ui::h());
    let r = ISLET * size;
    Rect::new(x - r, y - r, 2.0 * r, 2.0 * r)
}

/// Where those of `covers` show that are in the picture, and which each is: the nearest one first.
pub fn covers_at(frame: &Frame, covers: &[u64]) -> Vec<(Rect, usize)> {
    let cards = frame.cards.iter().rev();
    cards
        .filter_map(|card| {
            let i = covers.iter().position(|&cover| cover == card.cover)?;
            Some((place(frame, card), i))
        })
        .collect()
}

/// How much of a side panel's height its head takes.
pub const SIDE_HEAD: f32 = 204.0;

/// Draws the head of the side panel `r`: `game`'s cover, its Display Title and `line`.
pub fn side_head(gfx: &mut Gfx<'_>, ctx: &Ctx, look: Palette, r: Rect, game: &GameRow, line: &str) {
    const PAD: f32 = 30.0;
    let art = Rect::new(r.x + PAD + 4.0, r.y + PAD + 4.0, 96.0, 144.0);
    if !gfx.is_plain() {
        gfx.fill_rect(art.inset(-8.0), look.ink);
        gfx.fill_rect(art.inset(-4.0), bay::WHITE);
    }
    cover::draw_bay(gfx, art, game, &ctx.artwork.cover(&ctx.library, game));
    let x = art.x + art.w + 30.0;
    let room = r.x + r.w - PAD - x;
    let style = names(40, look.ink);
    let title = fit_lines(&game.title, room, 2, |s| gfx.measure(s, style));
    let mut y = art.y + (art.h - title.len() as f32 * 46.0 - 40.0) / 2.0;
    for text in title {
        let base = gfx.baseline(y, 46.0, style);
        gfx.text(x, base, &text, style, Align::Left);
        y += 46.0;
    }
    let style = words(26, Weight::SemiBold, look.ink);
    let line = ellipsize(line, room, |s| gfx.measure(s, style));
    let base = gfx.baseline(y + 4.0, 36.0, style);
    gfx.text(x, base, &line, style, Align::Left);
}

/// Draws the small box about the Game chosen in a grid: its Display Title, its System, and its
/// Playtime if `playtime` says so.
pub fn caption(gfx: &mut Gfx<'_>, look: Palette, game: &GameRow, playtime: bool) {
    const CAPTION: (f32, f32) = (580.0, 142.0);
    const PAD: f32 = 32.0;
    let (w, h) = CAPTION;
    let r = Rect::new(crate::ui::W - bay::MARGIN - w, crate::ui::h() - 116.0 - h, w, h);
    bay::panel(gfx, r, STEP, look.ink, look.paper);
    let room = w - 2.0 * PAD;
    let size = 46.0 * (room / gfx.measure(&game.title, names(46, look.ink)).max(1.0)).min(1.0);
    let style = names(size.max(32.0) as u16, look.ink);
    let title = ellipsize(&game.title, room, |s| gfx.measure(s, style));
    let y = gfx.baseline(r.y + 20.0, 58.0, style);
    gfx.text(r.x + PAD, y, &title, style, Align::Left);
    let Some(system) = systems::by_id(&game.system) else {
        return;
    };
    let mut line = system.name.to_owned();
    if playtime {
        line = format!("{line}, {}", self::playtime(game.playtime_secs));
    }
    let style = words(26, Weight::SemiBold, look.ink);
    let mut x = r.x + PAD;
    x += bay::swatch(gfx, x, r.y + 98.0, Colour::hex(system.colour), look) + 12.0;
    let y = gfx.baseline(r.y + 80.0, 36.0, style);
    let line = ellipsize(&line, r.x + w - PAD - x, |s| gfx.measure(s, style));
    gfx.text(x, y, &line, style, Align::Left);
}

/// Draws the box about `game`.
pub fn game_box(gfx: &mut Gfx<'_>, look: Palette, game: &GameRow) {
    let system = systems::by_id(&game.system).map(|s| (Some(Colour::hex(s.colour)), s.name));
    let facts = [
        ("Playtime", playtime(game.playtime_secs)),
        ("Last played", last_played_label(game.last_played)),
    ];
    fact_box(gfx, look, &game.title, system, &facts);
}

/// A playtime in words: "14 h 20 min".
pub fn playtime(secs: u64) -> String {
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
pub fn box_with_title(gfx: &mut Gfx<'_>, look: Palette, title: &str, below: f32) -> f32 {
    let (lines, size) = title_lines(gfx, title);
    let line_h = size as f32 * 1.08;
    let title_h = lines.len() as f32 * line_h;
    let h = (BOX_TOP + title_h + below + BOX_BOTTOM).max(BOX.h);
    bay::panel(gfx, Rect::new(BOX.x, BOX.y, BOX.w, h), STEP, look.ink, look.paper);
    if !gfx.is_plain() {
        // The corner that points at the shark.
        let (x, y) = (BOX.x - 32.0, BOX.y + 80.0);
        gfx.fill_rect(Rect::new(x, y + 12.0, 12.0, 16.0), look.ink);
        gfx.fill_rect(Rect::new(x + 8.0, y + 8.0, 24.0, 24.0), look.ink);
        gfx.fill_rect(Rect::new(x + 16.0, y + 12.0, 24.0, 16.0), look.paper);
    }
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
pub fn fact_box(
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

#[cfg(test)]
mod tests {
    use super::*;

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

    /// What a page writes is there at once on the first one, and with Reduced motion; on the next one
    /// it comes in after a moment.
    #[test]
    fn a_pages_words_come_in_when_another_was_shown() {
        let mut ctx = Ctx::empty();
        ctx.animate = true;
        let behind = Behind::default();
        let words = |ctx: &Ctx, page| {
            let make = || Scene::new(vec![vec![1]], false, false);
            behind.step(ctx, page, make, |_| {}).words
        };
        assert_eq!(words(&ctx, Page::Home).opacity, 1.0);
        assert_eq!(words(&ctx, Page::Home).opacity, 1.0);
        let start = words(&ctx, Page::Systems);
        assert_eq!((start.opacity, start.dy), (0.0, 32.0));
        behind.0.borrow_mut().since = 0.3;
        let on_the_way = words(&ctx, Page::Systems).opacity;
        assert!(on_the_way > 0.0 && on_the_way < 1.0, "{on_the_way}");
        behind.0.borrow_mut().since = 1.0;
        let there = words(&ctx, Page::Systems);
        assert_eq!((there.opacity, there.dy), (1.0, 0.0));
        ctx.animate = false;
        assert_eq!(words(&ctx, Page::Console).opacity, 1.0);
    }

    #[test]
    fn the_opening_hides_words_and_bars_and_survives_a_new_scene() {
        let mut ctx = Ctx::empty();
        ctx.animate = true;
        let behind = Behind::default();
        let words = |ctx: &Ctx| {
            let make = || Scene::new(vec![vec![1]], false, false);
            behind.step(ctx, Page::Home, make, |_| {}).words.opacity
        };
        assert_eq!(behind.bars().opacity, 1.0, "bars show where there is no scene");
        behind.open();
        assert_eq!((words(&ctx), behind.bars().opacity), (0.0, 0.0));
        behind.with(|scene| scene.open_at(2.0));
        behind.forget();
        words(&ctx);
        let at = behind.with(|scene| scene.opened()).flatten().unwrap();
        assert!((1.9..2.2).contains(&at), "{at}");
        assert!(behind.is_opening());
        behind.skip_opening();
        assert!(!behind.is_opening());
        {
            let mut state = behind.0.borrow_mut();
            (state.since, state.bars) = (1.0, 1.0);
        }
        assert_eq!((words(&ctx), behind.bars().opacity), (1.0, 1.0));
        behind.forget();
        words(&ctx);
        assert!(!behind.is_opening(), "only once");
        // Reduced motion.
        ctx.animate = false;
        behind.forget();
        behind.open();
        assert_eq!((words(&ctx), behind.bars().opacity), (1.0, 1.0));
        assert!(!behind.is_opening());
    }

    #[test]
    fn the_words_leave_with_a_thrown_handheld_and_come_back_with_a_caught_one() {
        let mut ctx = Ctx::empty();
        ctx.animate = true;
        let behind = Behind::default();
        let words = || {
            let make = || Scene::new(vec![vec![1]], false, false);
            behind.step(&ctx, Page::Details, make, |_| {}).words.opacity
        };
        assert_eq!(words(), 1.0);
        behind.throw();
        behind.0.borrow_mut().leaves = Some(1.0);
        assert_eq!((words(), behind.words(), behind.bars().opacity), (0.0, 0.0, 0.0));
        behind.catch();
        assert_eq!(words(), 0.0, "they come in again");
        behind.settle();
        assert_eq!((words(), behind.bars().opacity), (1.0, 1.0));
        behind.throw();
        behind.settle();
        assert_eq!(words(), 1.0, "after the Game");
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
}
