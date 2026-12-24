//! Settings → Library → Hidden games (US-15): every present Hidden Game with its cover, Display
//! Title and System, and on the shark's handheld. Confirm unhides the focused one, which returns to its
//! views.

use crate::ctx::Ctx;
use crate::library::db::GameRow;
use crate::screens::behind::{self, Shown};
use crate::systems;
use crate::ui::cover;
use crate::ui::desk::{self, Words};
use crate::ui::gfx::Gfx;
use crate::ui::input::{Action, Input, Pointer};
use crate::ui::lcd::{Icon, Lcd};
use crate::ui::nav::{Hint, Screen, Transition};
use crate::ui::scroll;
use crate::ui::{Rect, hit};

const TOP: f32 = desk::TOP + 94.0;
const ROW_H: f32 = 112.0;
const ROW_PITCH: f32 = 124.0;
const THUMB_W: f32 = 58.0;
const THUMB_H: f32 = 87.0;

/// The list's bottom edge.
fn bottom() -> f32 {
    desk::bottom()
}

pub struct HiddenGames {
    games: Vec<GameRow>,
    focus: usize,
    scroll: f32,
}

impl HiddenGames {
    pub fn new(ctx: &Ctx) -> HiddenGames {
        let mut screen = HiddenGames {
            games: Vec::new(),
            focus: 0,
            scroll: 0.0,
        };
        screen.reload(ctx);
        screen
    }

    /// Re-reads the Hidden Games, keeping the focus at the same place in the list.
    fn reload(&mut self, ctx: &Ctx) {
        self.games = ctx.library.hidden_games().unwrap_or_else(|e| {
            eprintln!("panthalassa: {e}");
            Vec::new()
        });
        self.focus = self.focus.min(self.games.len().saturating_sub(1));
    }

    fn move_focus(&mut self, dir: isize) {
        let last = self.games.len().saturating_sub(1) as isize;
        self.focus = (self.focus as isize + dir).clamp(0, last) as usize;
    }

    fn unhide(&mut self, i: usize, ctx: &mut Ctx) {
        let Some(game) = self.games.get(i) else {
            return;
        };
        if let Err(e) = ctx.library.set_hidden(game.id, false) {
            eprintln!("panthalassa: {e}");
        }
        ctx.revision += 1;
        self.focus = i;
        self.reload(ctx);
    }

    /// Where row `i` is drawn at the current scroll.
    fn row_rect(&self, i: usize) -> Rect {
        Rect::new(
            desk::LEFT,
            TOP + i as f32 * ROW_PITCH - self.scroll,
            desk::WIDTH,
            ROW_H,
        )
    }

    fn row_hits(&self) -> Vec<(Rect, usize)> {
        (0..self.games.len())
            .map(|i| (self.row_rect(i), i))
            .filter(|(r, _)| r.y + r.h > TOP && r.y < bottom())
            .collect()
    }

    /// Scrolls so the focused row shows, within the list as tall as this frame's canvas leaves it;
    /// run every frame, so a change of height (F11, a resize) re-clamps it. Returns the view's height.
    fn fit_scroll(&mut self) -> f32 {
        let content = self.games.len() as f32 * ROW_PITCH - (ROW_PITCH - ROW_H);
        let view = bottom() - TOP;
        let start = self.focus as f32 * ROW_PITCH;
        self.scroll = scroll::clamp(
            scroll::keep_visible(self.scroll, start, ROW_H, view),
            content,
            view,
        );
        view
    }
}

impl Screen for HiddenGames {
    fn title(&self) -> &str {
        "Hidden games"
    }

    fn handle(&mut self, input: Input, ctx: &mut Ctx) -> Transition {
        match input {
            Input::Action(Action::Up) => self.move_focus(-1),
            Input::Action(Action::Down) => self.move_focus(1),
            Input::Action(Action::Confirm) => self.unhide(self.focus, ctx),
            Input::Action(Action::Back) => return Transition::Pop,
            Input::Pointer(Pointer::Wheel { dy }) => self.move_focus(if dy > 0.0 { -1 } else { 1 }),
            Input::Pointer(Pointer::Click { x, y }) => match hit(&self.row_hits(), x, y) {
                Some(i) if i == self.focus => self.unhide(i, ctx),
                Some(i) => self.focus = i,
                None => {}
            },
            _ => {}
        }
        Transition::None
    }

    fn draw(&mut self, gfx: &mut Gfx<'_>, ctx: &Ctx) {
        const REACH: f32 = 6.0;
        let view = self.fit_scroll();
        let chosen = self.games.get(self.focus);
        let shown = match chosen {
            Some(game) => Shown::Game(game),
            None => Shown::Lcd(Lcd::icon(Icon::Bin, "0 hidden", "")),
        };
        let r = self.row_rect(self.focus);
        let moment = ctx.behind.desk(ctx, &shown, (r.x + r.w / 2.0, r.y + r.h / 2.0));
        behind::draw_desk(gfx, ctx, &moment.frame, &shown);
        let look = moment.look;
        gfx.with_layer(moment.words, |gfx| {
            let y = desk::heading(gfx, look, "Hidden games", desk::WIDTH);
            if self.games.is_empty() {
                let text = "No hidden Games. Hide a Game from its Options Menu.";
                let place = (desk::LEFT, y);
                desk::lines(gfx, place, desk::WIDTH, 2, desk::lead(look), text);
                return;
            }
            let (x, w) = (desk::LEFT - REACH, desk::WIDTH + 2.0 * REACH);
            gfx.clip(Some(Rect::new(x, TOP - REACH, w, view + 2.0 * REACH)));
            for (r, i) in self.row_hits() {
                let game = &self.games[i];
                let on = desk::plate(gfx, r, look, i == self.focus);
                let thumb = Rect::new(r.x + 22.0, r.y + (r.h - THUMB_H) / 2.0, THUMB_W, THUMB_H);
                let art = ctx.artwork.cover(&ctx.library, game);
                cover::draw_bay(gfx, thumb, game, &art);
                let rest = r.x + THUMB_W + 14.0;
                let words = Words {
                    name: &game.title,
                    sub: systems::by_id(&game.system).map_or("", |s| s.name),
                    ..Words::default()
                };
                let r = Rect::new(rest, r.y, r.x + r.w - rest, r.h);
                desk::row_words(gfx, r, on, words);
            }
            gfx.clip(None);
        });
    }

    fn hints(&self) -> Vec<Hint> {
        let back = Hint::new(&[Action::Back], "Back");
        if self.games.is_empty() {
            vec![back]
        } else {
            vec![Hint::new(&[Action::Confirm], "Unhide"), back]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui;

    fn screen(n: i64, focus: usize) -> HiddenGames {
        let games = (0..n)
            .map(|id| GameRow {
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
            })
            .collect();
        HiddenGames {
            games,
            focus,
            scroll: 0.0,
        }
    }

    #[test]
    fn a_taller_canvas_shows_and_clicks_more_rows() {
        let mut ctx = Ctx::empty();
        let mut hidden = screen(20, 0);
        assert_eq!(hidden.row_hits().len(), 7);
        ui::with_h(1200.0, || {
            assert_eq!(hidden.row_hits().len(), 8);
            let eighth = hidden.row_rect(7);
            let click = Pointer::Click {
                x: eighth.x + 10.0,
                y: eighth.y + 10.0,
            };
            hidden.handle(Input::Pointer(click), &mut ctx);
        });
        assert_eq!(hidden.focus, 7);
    }

    #[test]
    fn the_scroll_is_re_clamped_when_the_canvas_grows() {
        let mut hidden = screen(20, 19);
        // The last row's bottom at the bottom of the 822-tall list.
        assert_eq!(hidden.fit_scroll(), 822.0);
        assert_eq!(hidden.scroll, 19.0 * ROW_PITCH + ROW_H - 822.0);
        ui::with_h(1200.0, || {
            assert_eq!(hidden.fit_scroll(), 942.0);
            // No empty space left below the last row.
            assert_eq!(hidden.scroll, 20.0 * ROW_PITCH - (ROW_PITCH - ROW_H) - 942.0);
        });
    }
}
