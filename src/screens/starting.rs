//! The way from the menus into a Game: the shark throws the handheld at the player, the cover on its
//! screen fills the window and falls apart into ever larger pixels, and those open onto the Game.
//!
//! The Core loads while the window is all pixels, under the Game's name: that takes as long as it takes,
//! and nothing moves meanwhile. Reduced motion shows only that picture, and only for the loading.

use crate::artwork::Art;
use crate::ctx::{Ctx, Play};
use crate::systems;
use crate::ui::bay::{self, Palette, STEP, names, words};
use crate::ui::cover::ellipsize;
use crate::ui::gfx::{Align, Gfx, Layer, Pixels};
use crate::ui::input::{Action, Input, Pointer};
use crate::ui::text::Weight;
use crate::ui::theme::Colour;
use crate::ui::{Rect, W};

/// When the cover fills the window and turns into pixels, in seconds.
const FILLS: f32 = 1.0;
/// How long the pixels keep one size, and how often they grow.
const GROWS: f32 = 0.08;
const SIZES: u32 = 6;
/// When the pixels lose the cover's colours, and how long that takes.
const FADES: f32 = 1.2;
const FADES_FOR: f32 = 0.35;
/// When nothing is left of the cover: the Core loads.
const READY: f32 = 1.6;
/// When the Game's name comes, after most of a title on the cover has gone.
const NAMES: f32 = 1.34;
/// How long the pixels take to open onto the Game.
const OPENS_FOR: f32 = 0.4;
/// The longest a picture counts for, should the window have been held up, by a Core that took long to
/// load, say.
const LONGEST: f64 = 0.1;

/// A Game that is starting.
pub struct Starting {
    play: Play,
    cover: Pixels,
    colour: Colour,
    moves: bool,
    /// The Minimal design: the name on a plain background.
    plain: bool,
    t: f32,
    /// Whether the picture that waits for the Core has been there.
    waited: bool,
    /// How long ago the Core was there.
    opened: Option<f32>,
    /// It never gets further than waiting, for a screenshot.
    held: bool,
}

/// What a player's press does while a Game starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    /// Back: the Game doesn't start.
    Cancel,
    /// Anything else: it starts at once.
    Hurry,
}

impl Press {
    /// What the `inputs` of one event do, which was a press if `is_press`.
    pub fn of(inputs: &[Input], is_press: bool) -> Option<Press> {
        let is_back = |i: &Input| matches!(i, Input::Action(Action::Back) | Input::Pointer(Pointer::Back));
        if inputs.iter().any(is_back) {
            Some(Press::Cancel)
        } else {
            is_press.then_some(Press::Hurry)
        }
    }
}

impl Starting {
    /// Starts `play`'s Game from the menus as they are.
    pub fn new(gfx: &mut Gfx<'_>, ctx: &Ctx, play: Play) -> Starting {
        let moves = ctx.animate && !ctx.plain;
        let system = systems::by_id(&play.game.system);
        let colour = Colour::hex(system.map_or(0x5B6477, |s| s.colour));
        let cover = match ctx.artwork.cover(&ctx.library, &play.game) {
            Art::Ready(picture) => bay::picture_cover(&picture),
            _ => bay::drawn_cover(gfx, &play.game.title, system.map_or("", |s| s.short), colour),
        };
        if moves {
            ctx.behind.throw();
        }
        Starting {
            plain: ctx.plain,
            ..Starting::with(play, cover, colour, moves)
        }
    }

    fn with(play: Play, cover: Pixels, colour: Colour, moves: bool) -> Starting {
        Starting {
            play,
            cover,
            colour,
            moves,
            plain: false,
            t: if moves { 0.0 } else { READY },
            waited: false,
            opened: None,
            held: false,
        }
    }

    /// The start of a Game from its Save State in slot 2, with a red cover.
    #[cfg(test)]
    pub fn for_tests(moves: bool) -> Starting {
        let game = crate::library::db::GameRow {
            id: 1,
            system: "snes".into(),
            rel_path: "snes/Chrono Trigger.sfc".into(),
            title: "Chrono Trigger".into(),
            search_title: "Chrono Trigger".into(),
            date_added: 0,
            last_played: None,
            playtime_secs: 0,
            favorite: false,
            release_date: None,
        };
        let start = crate::ctx::Start::Slot(2);
        let cover = ((2, 3), [200, 0, 0, 255].repeat(6));
        Starting::with(Play { game, start }, cover, Colour::hex(0x00FF00), moves)
    }

    /// The same, but it stays where it waits for the Core.
    pub fn held(mut self) -> Starting {
        self.held = true;
        self
    }

    /// Moves on by `dt` seconds. Returns what to play, once: load it now.
    pub fn step(&mut self, dt: f64) -> Option<Play> {
        let dt = dt.min(LONGEST) as f32;
        if let Some(opened) = &mut self.opened {
            *opened += dt.min(1.0 / 30.0);
            return None;
        }
        self.t = (self.t + dt).min(READY);
        if self.t < READY || self.held {
            return None;
        }
        if !std::mem::replace(&mut self.waited, true) {
            // Its picture has to be there before the Core loads.
            return None;
        }
        self.opened = Some(0.0);
        Some(self.play.clone())
    }

    /// Goes straight to loading.
    pub fn hurry(&mut self) {
        self.t = READY;
    }

    /// Whether the menus still show, or the picture that waits.
    pub fn is_waiting(&self) -> bool {
        self.opened.is_none()
    }

    pub fn is_over(&self) -> bool {
        self.opened.is_some_and(|t| !self.moves || t >= OPENS_FOR)
    }

    /// Draws it over everything.
    pub fn draw(&self, gfx: &mut Gfx<'_>, look: Palette) {
        if self.t < FILLS || self.is_over() {
            return;
        }
        if self.plain {
            gfx.fill_window(bay::ground(look));
            return self.draw_name(gfx, look);
        }
        let (w, h) = gfx.window_size();
        let light = self.colour.mix(bay::WHITE, 0.35);
        let mosaic = mosaic(self.t, self.opened, &self.cover, h / w.max(1.0), light);
        gfx.draw_over_the_window(&mosaic);
        let opacity = match self.opened {
            None => ((self.t - NAMES) / 0.12).clamp(0.0, 1.0),
            Some(t) => 1.0 - (t / 0.14).min(1.0),
        };
        let layer = Layer {
            opacity,
            ..Layer::NONE
        };
        gfx.with_layer(layer, |gfx| self.draw_name(gfx, look));
    }

    fn draw_name(&self, gfx: &mut Gfx<'_>, look: Palette) {
        const WIDEST: f32 = 1500.0;
        const PAD: f32 = 96.0;
        const LEAD_H: f32 = 60.0;
        const TITLE_H: f32 = 124.0;
        const EDGE: f32 = 52.0;
        let room = WIDEST - 2.0 * PAD;
        let lead = words(48, Weight::SemiBold, look.ink);
        let wide = gfx.measure(&self.play.game.title, names(112, look.ink));
        let title = names((112.0 * (room / wide.max(1.0)).clamp(0.5, 1.0)) as u16, look.ink);
        let text = ellipsize(&self.play.game.title, room, |s| gfx.measure(s, title));
        let w = gfx.measure(&text, title).max(gfx.measure("Starting", lead)) + 2.0 * PAD;
        let h = LEAD_H + TITLE_H + 2.0 * EDGE;
        let r = Rect::new((W - w) / 2.0, (crate::ui::h() - h) / 2.0, w, h);
        bay::panel(gfx, r, STEP, look.ink, look.paper);
        let base = gfx.baseline(r.y + EDGE, LEAD_H, lead);
        gfx.text(W / 2.0, base, "Starting", lead, Align::Centre);
        let base = gfx.baseline(r.y + EDGE + LEAD_H, TITLE_H, title);
        gfx.text(W / 2.0, base, &text, title, Align::Centre);
    }
}

/// How large the pixels are at `t`, on the design 1920 wide.
fn pixel(t: f32) -> f32 {
    let grown = (((t - FILLS) / GROWS).max(0.0) as u32).min(SIZES);
    3.0 * (grown as f32 * 0.9).exp2()
}

/// A number from 0 to 1 for the pixel (`x`, `y`), always the same one.
fn chance(x: u32, y: u32) -> f32 {
    let mut n = x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA77);
    n = (n ^ (n >> 15)).wrapping_mul(0x2C1B_3C6D);
    n = (n ^ (n >> 12)).wrapping_mul(0x297A_2D39);
    ((n ^ (n >> 15)) >> 8) as f32 / (1 << 24) as f32
}

/// The window `t` seconds into the start, `opened` seconds after the Core was there: square pixels
/// from its left edge on, over a window `tall` times as tall as wide. They show the middle of the
/// `cover` as wide as the window, then white and `light` checks, then nothing.
fn mosaic(t: f32, opened: Option<f32>, cover: &Pixels, tall: f32, light: Colour) -> Pixels {
    let across = (W / pixel(t)).round().max(1.0);
    let (w, h) = (across as u32, (across * tall).ceil().max(1.0) as u32);
    let faded = (t - FADES) / FADES_FOR;
    let gone = opened.map_or(0.0, |t| t / OPENS_FOR);
    // As large as on the handheld's screen, which is a little wider than the window.
    const ZOOM: f32 = 1.03;
    let ((cover_w, cover_h), pixels) = cover;
    let (cw, ch) = (*cover_w as f32, *cover_h as f32);
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let chance = chance(x, y);
            let c = if chance < gone {
                [0; 4]
            } else if chance < faded {
                let c = if (x + y) % 2 == 0 { bay::WHITE } else { light };
                [c.r, c.g, c.b, 255]
            } else {
                let u = 0.5 + ((x as f32 + 0.5) / across - 0.5) / ZOOM;
                let v = 0.5 + ((y as f32 + 0.5) / across - tall / 2.0) / ZOOM * cw / ch;
                let at = |u: f32, n: u32| ((u * n as f32).max(0.0) as u32).min(n - 1);
                let i = (at(v, *cover_h) * cover_w + at(u, *cover_w)) as usize * 4;
                [pixels[i], pixels[i + 1], pixels[i + 2], 255]
            };
            out.extend_from_slice(&c);
        }
    }
    ((w, h), out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ctx::Start;

    const DT: f64 = 1.0 / 60.0;
    const RED: [u8; 4] = [200, 0, 0, 255];
    const GREEN: Colour = Colour::hex(0x00FF00);

    /// Steps until there is something to play; returns after how many pictures.
    fn until_it_plays(s: &mut Starting) -> usize {
        (1..=600)
            .find(|_| {
                let play = s.step(DT);
                assert!(play.is_none_or(|p| p.start == Start::Slot(2)));
                !s.is_waiting()
            })
            .expect("it starts")
    }

    #[test]
    fn the_core_loads_once_nothing_is_left_of_the_cover_and_then_the_pixels_open() {
        let mut s = Starting::for_tests(true);
        let pictures = until_it_plays(&mut s);
        assert!((95..100).contains(&pictures), "{pictures}");
        assert!(!s.is_over());
        // The Core took five seconds, which don't count.
        assert!(s.step(5.0).is_none());
        assert!(!s.is_over());
        let opens = (1..60).find(|_| {
            assert!(s.step(DT).is_none(), "it plays once");
            s.is_over()
        });
        assert!((18..26).contains(&opens.unwrap()), "{opens:?}");
    }

    #[test]
    fn a_hurried_start_and_reduced_motion_show_the_name_for_one_picture_before_the_core_loads() {
        let mut hurried = Starting::for_tests(true);
        hurried.step(DT);
        hurried.hurry();
        assert_eq!(until_it_plays(&mut hurried), 2);
        assert!(!hurried.is_over(), "it still opens");

        let mut still = Starting::for_tests(false);
        assert_eq!(until_it_plays(&mut still), 2);
        assert!(still.is_over(), "nothing moves");
    }

    #[test]
    fn a_held_start_never_plays() {
        let mut s = Starting::for_tests(true).held();
        assert!((0..600).all(|_| s.step(DT).is_none()));
        assert!(s.is_waiting());
    }

    #[test]
    fn back_cancels_and_any_other_press_hurries() {
        let act = Input::Action;
        assert_eq!(Press::of(&[act(Action::Back)], true), Some(Press::Cancel));
        assert_eq!(
            Press::of(&[Input::Pointer(Pointer::Back)], false),
            Some(Press::Cancel)
        );
        assert_eq!(Press::of(&[act(Action::Confirm)], true), Some(Press::Hurry));
        assert_eq!(
            Press::of(&[], true),
            Some(Press::Hurry),
            "a key without a meaning"
        );
        let moved = Input::Pointer(Pointer::Move { x: 1.0, y: 1.0 });
        assert_eq!(Press::of(&[moved], false), None);
    }

    #[test]
    fn the_pixels_grow_lose_the_covers_colours_and_go() {
        let cover = ((2, 3), RED.repeat(6));
        let at = |t, opened| mosaic(t, opened, &cover, 9.0 / 16.0, GREEN);
        let all = |pixels: &Pixels, colours: &[[u8; 4]]| {
            pixels
                .1
                .as_chunks::<4>()
                .0
                .iter()
                .all(|c| colours.iter().any(|x| x == c))
        };
        let white = [bay::WHITE.r, bay::WHITE.g, bay::WHITE.b, 255];
        let checks = [white, [0, 255, 0, 255]];

        let first = at(FILLS, None);
        assert_eq!(first.0, (640, 360));
        assert!(all(&first, &[RED]));
        let waits = at(READY, None);
        assert!(waits.0.0 < 20, "{:?}", waits.0);
        assert!(all(&waits, &checks), "nothing is left of the cover");
        let gone = |p: &Pixels| {
            p.1.as_chunks::<4>().0.iter().filter(|c| c[3] == 0).count() as f32 / (p.1.len() / 4) as f32
        };
        let half = gone(&at(READY, Some(OPENS_FOR / 2.0)));
        assert!((0.3..0.7).contains(&half), "{half}");
        assert_eq!(gone(&at(READY, Some(OPENS_FOR))), 1.0);
        for ((w, h), pixels) in [first, waits] {
            assert_eq!(pixels.len(), (w * h * 4) as usize);
        }
    }
}
