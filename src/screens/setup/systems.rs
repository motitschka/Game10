//! Step 1, "Pick your Systems": every System as a tile to tick.

use super::{Button, CONTENT_Y, Go, Model, Step, mark};
use crate::ctx::Ctx;
use crate::emulators;
use crate::systems::{Kind, SYSTEMS, System};
use crate::ui::bay::{self, Palette, STEP, words};
use crate::ui::cover::{ellipsize, fit_lines};
use crate::ui::desk;
use crate::ui::gfx::{Align, Gfx};
use crate::ui::input::{Action, Input, Pointer};
use crate::ui::lcd::{Icon, Lcd};
use crate::ui::nav::Hint;
use crate::ui::text::Weight;
use crate::ui::theme::Colour;
use crate::ui::{Rect, hit};

const COLS: usize = 4;
const GAP: f32 = 13.0;
const TILE_H: f32 = 112.0;
const TILE_W: f32 = (desk::WIDTH - (COLS - 1) as f32 * GAP) / COLS as f32;

/// Where System `i`'s tile is.
fn tile(i: usize) -> Rect {
    let (row, col) = (i / COLS, i % COLS);
    let x = desk::LEFT + col as f32 * (TILE_W + GAP);
    Rect::new(x, CONTENT_Y + row as f32 * (TILE_H + GAP), TILE_W, TILE_H)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Focus {
    /// A System's tile, by its index in `SYSTEMS`.
    Tile(usize),
    SelectAll,
    Button(Button),
}

pub struct Systems {
    focus: Focus,
    /// The tile Up from the bottom row returns to.
    last_tile: usize,
    tile_hits: Vec<(Rect, usize)>,
    select_all_hit: Option<Rect>,
}

impl Systems {
    pub fn new() -> Systems {
        Systems {
            focus: Focus::Tile(0),
            last_tile: 0,
            tile_hits: Vec::new(),
            select_all_hit: None,
        }
    }

    fn focus_tile(&mut self, i: usize) {
        self.focus = Focus::Tile(i);
        self.last_tile = i;
    }

    fn move_focus(&mut self, action: Action) {
        let n = SYSTEMS.len();
        let bottom = [
            Focus::Button(Button::Back),
            Focus::SelectAll,
            Focus::Button(Button::Continue),
        ];
        match self.focus {
            Focus::Tile(i) => {
                let col = i % COLS;
                match action {
                    Action::Left if col > 0 => self.focus_tile(i - 1),
                    Action::Right if col + 1 < COLS && i + 1 < n => self.focus_tile(i + 1),
                    Action::Up if i >= COLS => self.focus_tile(i - COLS),
                    Action::Down if i + COLS < n => self.focus_tile(i + COLS),
                    // From the row above the last, onto the last row's end.
                    Action::Down if i / COLS < (n - 1) / COLS => self.focus_tile(n - 1),
                    Action::Down => self.focus = Focus::Button(Button::Continue),
                    _ => {}
                }
            }
            _ => {
                let at = bottom.iter().position(|&f| f == self.focus).unwrap_or(0);
                match action {
                    Action::Left if at > 0 => self.focus = bottom[at - 1],
                    Action::Right if at + 1 < bottom.len() => self.focus = bottom[at + 1],
                    Action::Up => self.focus = Focus::Tile(self.last_tile),
                    _ => {}
                }
            }
        }
    }

    fn select_all(model: &mut Model) {
        model.ticked.iter_mut().for_each(|on| *on = true);
    }

    fn confirm(&mut self, model: &mut Model) -> Go {
        match self.focus {
            Focus::Tile(i) => model.ticked[i] = !model.ticked[i],
            Focus::SelectAll => Systems::select_all(model),
            Focus::Button(Button::Back) => return Go::Back,
            Focus::Button(Button::Continue) => return Go::Next,
        }
        Go::Stay
    }

    fn draw_tile(&self, gfx: &mut Gfx<'_>, look: Palette, i: usize, ticked: bool) {
        const PAD: f32 = 18.0;
        const MARK: f32 = 44.0;
        const NAME_H: f32 = 28.0;
        const SUB_H: f32 = 26.0;
        let (system, r) = (&SYSTEMS[i], tile(i));
        let on = desk::look_of(look, self.focus == Focus::Tile(i));
        // One that isn't ticked is duller, unless it is the chosen one.
        let dull = !ticked && self.focus != Focus::Tile(i);
        let paper = on.paper.mix(on.ink, if dull { 0.14 } else { 0.0 });
        bay::panel(gfx, r, STEP, on.ink, paper);
        let y = r.y + (r.h - MARK) / 2.0;
        let colour = Colour::hex(system.colour);
        mark(gfx, (r.x + PAD, y), MARK, colour, on, ticked);
        let x = r.x + PAD + MARK + 15.0;
        let room = r.x + r.w - 12.0 - x;
        let style = words(25, Weight::Bold, on.ink);
        let names = fit_lines(system.name, room, 2, |s| gfx.measure(s, style));
        let mut y = r.y + (r.h - names.len() as f32 * NAME_H - SUB_H) / 2.0;
        for name in &names {
            let base = gfx.baseline(y, NAME_H, style);
            gfx.text(x, base, name, style, Align::Left);
            y += NAME_H;
        }
        let style = words(19, Weight::Medium, on.ink);
        let sub = ellipsize(&plays_in(system), room, |s| gfx.measure(s, style));
        let base = gfx.baseline(y, SUB_H, style);
        gfx.text(x, base, &sub, style, Align::Left);
    }
}

/// What a tile says about where the System plays.
fn plays_in(system: &System) -> String {
    match (system.kind, emulators::for_system(system)) {
        (Kind::External, Some(emulator)) => format!("Needs {}", emulator.name),
        (Kind::Upcoming, _) => "Not playable yet".to_owned(),
        _ => "Plays in Panthalassa".to_owned(),
    }
}

/// "8 Systems selected".
fn selected_label(n: usize) -> String {
    match n {
        1 => "1 System selected".to_owned(),
        n => format!("{n} Systems selected"),
    }
}

impl Step for Systems {
    fn title(&self) -> &'static str {
        "Pick your Systems"
    }

    fn explanation(&self) -> &'static str {
        "Tick the ones you have Games for. You can add folders for others later."
    }

    fn can_continue(&self, model: &Model) -> bool {
        model.ticked().next().is_some()
    }

    fn handle(&mut self, input: Input, model: &mut Model, _: &mut Ctx) -> Go {
        match input {
            Input::Action(Action::Sort) => Systems::select_all(model),
            Input::Action(Action::Confirm) => return self.confirm(model),
            Input::Action(action) if action.is_direction() => self.move_focus(action),
            Input::Pointer(Pointer::Move { x, y }) => {
                if let Some(i) = hit(&self.tile_hits, x, y) {
                    self.focus_tile(i);
                }
            }
            Input::Pointer(Pointer::Click { x, y }) => {
                if let Some(i) = hit(&self.tile_hits, x, y) {
                    self.focus_tile(i);
                    return self.confirm(model);
                }
                if self.select_all_hit.is_some_and(|r| r.contains(x, y)) {
                    Systems::select_all(model);
                }
            }
            _ => {}
        }
        Go::Stay
    }

    fn draw(&mut self, gfx: &mut Gfx<'_>, model: &Model, _: &Ctx, look: Palette) {
        self.tile_hits.clear();
        for (i, &ticked) in model.ticked.iter().enumerate() {
            self.draw_tile(gfx, look, i, ticked);
            self.tile_hits.push((tile(i), i));
        }
    }

    fn lcd(&self, model: &Model, _: &Ctx) -> Lcd {
        match self.focus {
            Focus::Tile(i) => Lcd::System(SYSTEMS[i].name, SYSTEMS[i].colour, model.ticked[i]),
            _ => Lcd::icon(Icon::Fin, selected_label(model.ticked().count()), ""),
        }
    }

    fn watched(&self) -> Option<(f32, f32)> {
        match self.focus {
            Focus::Tile(i) => Some((tile(i).x + TILE_W / 2.0, tile(i).y + TILE_H / 2.0)),
            _ => None,
        }
    }

    fn extra(&self) -> Option<(&'static str, bool)> {
        Some(("Select all", self.focus == Focus::SelectAll))
    }

    fn extra_at(&mut self, r: Rect) {
        self.select_all_hit = Some(r);
    }

    fn note(&self, model: &Model) -> String {
        selected_label(model.ticked().count())
    }

    fn hints(&self, _: &Model) -> Vec<Hint> {
        let a = match self.focus {
            Focus::Tile(_) => "Tick",
            Focus::SelectAll => "Select all",
            Focus::Button(Button::Back) => "Quit",
            Focus::Button(Button::Continue) => "Continue",
        };
        vec![
            Hint::new(&[Action::Confirm], a),
            Hint::new(&[Action::Sort], "Select all"),
        ]
    }

    fn focused_button(&self) -> Option<Button> {
        match self.focus {
            Focus::Button(b) => Some(b),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::Setup;
    use super::super::tests::act;
    use super::*;
    use std::path::PathBuf;

    fn ticked(setup: &Setup) -> Vec<&'static str> {
        setup.model.ticked().map(|s| s.id).collect()
    }

    #[test]
    fn a_ticks_and_unticks_the_focused_tile_and_none_start_ticked() {
        let ctx = &mut Ctx::empty();
        let mut setup = Setup::new(PathBuf::from("/g"));
        assert!(ticked(&setup).is_empty());
        act(&mut setup, ctx, Action::Right);
        act(&mut setup, ctx, Action::Right);
        act(&mut setup, ctx, Action::Confirm);
        act(&mut setup, ctx, Action::Down);
        act(&mut setup, ctx, Action::Confirm);
        assert_eq!(ticked(&setup), ["snes", "gc"], "in System Order");
        act(&mut setup, ctx, Action::Confirm);
        assert_eq!(ticked(&setup), ["snes"]);
    }

    #[test]
    fn select_all_ticks_every_system() {
        let ctx = &mut Ctx::empty();
        let mut setup = Setup::new(PathBuf::from("/g"));
        act(&mut setup, ctx, Action::Confirm);
        act(&mut setup, ctx, Action::Sort);
        assert_eq!(ticked(&setup).len(), SYSTEMS.len());
        assert_eq!(selected_label(SYSTEMS.len()), "19 Systems selected");
        assert_eq!(selected_label(1), "1 System selected");
    }

    #[test]
    fn continue_is_blocked_until_a_system_is_ticked() {
        let ctx = &mut Ctx::empty();
        let mut setup = Setup::new(PathBuf::from("/g"));
        // Down past the five rows to Continue, then A.
        for _ in 0..5 {
            act(&mut setup, ctx, Action::Down);
        }
        act(&mut setup, ctx, Action::Confirm);
        assert_eq!(setup.step(), 1, "nothing is ticked");
        for action in [Action::Up, Action::Up, Action::Right, Action::Confirm] {
            act(&mut setup, ctx, action);
        }
        assert_eq!(ticked(&setup), ["ps1"]);
        act(&mut setup, ctx, Action::Down);
        act(&mut setup, ctx, Action::Down);
        act(&mut setup, ctx, Action::Confirm);
        assert_eq!(
            setup.step(),
            3,
            "PlayStation needs no emulator, so step 2 is passed over"
        );
    }

    #[test]
    fn tiles_say_where_each_system_plays() {
        let by_id = |id| SYSTEMS.iter().find(|s| s.id == id).unwrap();
        assert_eq!(plays_in(by_id("nes")), "Plays in Panthalassa");
        assert_eq!(plays_in(by_id("wiiu")), "Needs Cemu");
        assert_eq!(plays_in(by_id("gc")), "Plays in Panthalassa");
        assert_eq!(plays_in(by_id("ps4")), "Needs shadPS4");
        assert_eq!(plays_in(by_id("switch2")), "Not playable yet");
        assert_eq!(plays_in(by_id("ps5")), "Not playable yet");
    }
}
