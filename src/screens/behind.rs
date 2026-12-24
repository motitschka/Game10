//! What Home, the Carousel, a Console Page and a Details Page share in the Checker Bay look: the [`Scene`] behind
//! them, in which the shark goes from one to the other, the covers in it, and the box about what is
//! chosen.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use super::details::last_played_label;
use crate::artwork::Art;
use crate::ctx::Ctx;
use crate::library::db::GameRow;
use crate::scene::{Card, Frame, Scene};
use crate::systems;
use crate::ui::Rect;
use crate::ui::anim::lerp;
use crate::ui::bay::{self, NAVY, Palette, STEP, YELLOW, names, words};
use crate::ui::cover::{self, ellipsize, fit_lines};
use crate::ui::gfx::{Align, CoverLook, Gfx, Layer};
use crate::ui::text::Weight;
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
}

/// A screen's picture of the scene.
pub struct Moment {
    pub frame: Frame,
    pub look: Palette,
    /// The time since the last picture, in seconds.
    pub dt: f32,
    /// What the screen writes over the scene comes in while the shark is on its way.
    pub words: Layer,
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
        let state = &mut *self.0.borrow_mut();
        let now = Instant::now();
        // No longer than a tenth of a second at once, should the window have been held up.
        let dt = state
            .drawn
            .map_or(0.0, |then| (now - then).as_secs_f32().min(0.1));
        state.drawn = Some(now);
        let is_new = state.scene.is_none();
        let scene = state.scene.get_or_insert_with(make);
        scene.set_still(!ctx.animate);
        scene.set_evening(ctx.evening);
        show(scene);
        if is_new {
            scene.rest();
            state.since = f32::INFINITY;
        } else if state.page != Some(page) {
            state.since = 0.0;
        }
        state.page = Some(page);
        state.since += if ctx.animate { dt } else { f32::INFINITY };
        let come = ((state.since - WORDS_WAIT) / WORDS_TAKE).clamp(0.0, 1.0);
        Moment {
            frame: scene.step(dt),
            look: Palette::at(scene.evening()),
            dt,
            words: Layer {
                dx: 0.0,
                dy: lerp(WORDS_RISE, 0.0, 1.0 - (1.0 - come).powi(3)),
                opacity: come,
            },
        }
    }

    /// The next screen stands where it is at once, without the shark jumping there.
    pub fn forget(&self) {
        self.0.borrow_mut().scene = None;
    }

    /// Does `act` to the scene, if there is one.
    pub fn with<T>(&self, act: impl FnOnce(&mut Scene) -> T) -> Option<T> {
        self.0.borrow_mut().scene.as_mut().map(act)
    }
}

/// What a cover in the scene shows.
pub enum Face<'a> {
    Game(&'a GameRow),
    /// A title over a line below it, for a card that isn't a Game's.
    Title(&'a str, String),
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
                Face::Title(..) => Art::Placeholder,
            };
            Some((card, face, art))
        })
        .collect();
    if gfx.has_scene() {
        for (card, face, art) in &arts {
            dress(gfx, card.cover, face, art);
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
    for near in &frame.near {
        let r = around(frame, near.middle);
        let colour = Colour::hex(systems::SYSTEMS[near.system].colour);
        bay::panel(gfx, r.inset(r.w * 0.12), STEP, bay::WHITE, colour);
    }
    for (card, face, art) in arts.iter().rev() {
        let r = place(frame, card);
        gfx.fill_rect(
            r.inset(-5.0),
            if card.border < 0.001 { YELLOW } else { bay::WHITE },
        );
        match (face, art) {
            (Face::Game(_), Art::Ready(picture)) => gfx.draw_picture(picture, r, 0.0),
            (Face::Game(game), _) => cover::draw(gfx, r, game, art, false, false),
            (Face::Title(..), _) => {
                gfx.fill_rect(r, YELLOW);
                let style = words(28, Weight::Bold, NAVY);
                let base = gfx.baseline(r.y, r.h, style);
                gfx.text(r.x + r.w / 2.0, base, "See all", style, Align::Centre);
            }
        }
    }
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

/// A square on the canvas round the islet whose middle is at `middle`.
pub fn around(frame: &Frame, middle: [f32; 3]) -> Rect {
    let [x, y, size] = frame.spot(middle, crate::ui::h());
    let r = 1.9 * size;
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
