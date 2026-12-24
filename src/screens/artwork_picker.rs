//! Choose artwork (FR-ART-2, US-18): the other SteamGridDB covers for one Game, opened from the
//! Options Menu, whose panel it takes the place of, after `art` in
//! `design/panthalassa/32-checker-bay-screens.js`: a grid of previews, with the one the Game shows now
//! marked "In use". Choosing one keeps it for good and goes back to the Options Menu, which shows it;
//! Back changes nothing. Without results it says why (FR-ART-3).

use std::cell::Cell;
use std::sync::Arc;

use crate::artwork::{Art, Candidate, Candidates, Kind, Reason};
use crate::ctx::Ctx;
use crate::library::db::GameRow;
use crate::screens::behind::{self, SIDE_HEAD};
use crate::screens::message::Message;
use crate::ui::bay::{self, Palette, STEP, names, words};
use crate::ui::cover::ellipsize;
use crate::ui::desk;
use crate::ui::gfx::{Align, Gfx};
use crate::ui::input::{Action, Input, Pointer};
use crate::ui::nav::{Covers, Hint, Screen, Transition};
use crate::ui::scroll;
use crate::ui::text::Weight;
use crate::ui::{self, Rect, hit};

/// The space inside the panel, at its sides and at its bottom.
const PAD: f32 = 30.0;
const PAD_BELOW: f32 = 22.0;
/// Previews per row, the space between them, and their size: a cover over a word.
const COLS: usize = 3;
const GAP: f32 = 14.0;
const CELL_W: f32 = 200.0;
const CELL_PAD: f32 = 12.0;
const ART_H: f32 = (CELL_W - 2.0 * CELL_PAD) * 1.5;
const CELL_H: f32 = ART_H + 2.0 * CELL_PAD + 38.0;
const PITCH: f32 = CELL_H + GAP;
/// The line under the grid that says who made the focused cover.
const CREDIT_H: f32 = 46.0;
/// How far one wheel notch scrolls.
const WHEEL_STEP: f32 = 80.0;

/// The grid scrolls between these, inside the panel, which ends above the hint bar.
fn grid_top() -> f32 {
    desk::side(0.0, false).y + SIDE_HEAD
}
fn grid_bottom() -> f32 {
    desk::hints_top() - 12.0 - PAD_BELOW - CREDIT_H
}

/// The height of `n` previews' rows.
fn content_h(n: usize) -> f32 {
    (n.div_ceil(COLS) as f32 * PITCH - GAP).max(0.0)
}

fn view_h() -> f32 {
    grid_bottom() - grid_top()
}

const CHOOSE_FAILED_TITLE: &str = "Couldn't keep that artwork";

/// What the picker says instead of a grid: a heading and a line under it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub heading: String,
    pub body: String,
}

pub struct ArtworkPicker {
    game: GameRow,
    /// The focused preview, the scroll offset, and whether focus was put on the current one yet.
    focus: usize,
    scroll: f32,
    placed: bool,
    /// Scroll the focused preview into view on the next draw.
    reveal: bool,
    /// The canvas height (`ui::h`) the grid was last drawn at; a resize scrolls the focused preview
    /// into view again.
    scroll_h: f32,
    /// Whether there were previews to choose from, as of the last look, for the hints.
    choosable: bool,
    /// Whether the candidates were asked for yet: the first ask tries again lists that failed to
    /// arrive when the picker was open before.
    asked: Cell<bool>,
    /// Where the panel and the previews were last drawn.
    panel: Rect,
    cell_hits: Vec<(Rect, usize)>,
}

impl ArtworkPicker {
    pub fn new(game: GameRow) -> ArtworkPicker {
        ArtworkPicker {
            game,
            focus: 0,
            scroll: 0.0,
            placed: false,
            reveal: false,
            scroll_h: ui::h(),
            choosable: false,
            asked: Cell::new(false),
            panel: desk::side(0.0, false),
            cell_hits: Vec::new(),
        }
    }

    pub fn focused(&self) -> usize {
        self.focus
    }

    /// The SteamGridDB results; asking queues the lookup the first time.
    pub fn candidates(&self, ctx: &Ctx) -> Candidates {
        if !self.asked.replace(true) {
            ctx.artwork.retry_failed(&self.game);
        }
        ctx.artwork.candidates(&ctx.library, &self.game, Kind::Cover)
    }

    /// The index of the preview the Game shows now, in `list`.
    pub fn current(&self, ctx: &Ctx, list: &[Candidate]) -> Option<usize> {
        let id = ctx.artwork.chosen(&ctx.library, &self.game, Kind::Cover)?;
        list.iter().position(|c| c.id == id)
    }

    /// The previews once they are there, with focus kept on one of them: the first time they arrive,
    /// on the current one.
    fn list(&mut self, ctx: &Ctx) -> Option<Arc<[Candidate]>> {
        let list = match self.candidates(ctx) {
            Candidates::Ready(list) if !list.is_empty() => list,
            _ => {
                self.choosable = false;
                return None;
            }
        };
        self.choosable = true;
        if !self.placed {
            self.placed = true;
            self.focus = self.current(ctx, &list).unwrap_or(0);
            self.reveal = true;
        }
        self.focus = self.focus.min(list.len() - 1);
        Some(list)
    }

    /// What to say instead of a grid, if there are no previews to show.
    pub fn notice(&self, ctx: &Ctx) -> Option<Notice> {
        let notice = |heading: &str, body: &str| {
            Some(Notice {
                heading: heading.to_owned(),
                body: body.to_owned(),
            })
        };
        match self.candidates(ctx) {
            Candidates::Ready(list) if !list.is_empty() => None,
            Candidates::Ready(_) => notice(
                "SteamGridDB has no covers for this Game",
                "Games without any show their Display Title and System instead.",
            ),
            Candidates::Loading => notice("Looking on SteamGridDB…", ""),
            Candidates::Unavailable(Reason::NoKey) => notice(
                "Choosing artwork needs a SteamGridDB API key",
                "Put it in ~/.config/panthalassa/secrets.toml as steamgriddb_api_key = \"…\", \
                 then restart Panthalassa. Until then, Games show their Display Title and System.",
            ),
            Candidates::Unavailable(Reason::NoMatch) => notice(
                &format!("SteamGridDB has no match for “{}”", self.game.title),
                "Renaming the Game to its official title searches again.",
            ),
            Candidates::Unavailable(Reason::Failed) => notice(
                "Couldn't reach SteamGridDB",
                "Check the connection and the API key, then open Choose artwork again to retry. \
                 If that still fails, restart Panthalassa.",
            ),
        }
    }

    /// The preview under the pointer, among `n`, if it shows inside the grid.
    fn grid_hit(&self, x: f32, y: f32, n: usize) -> Option<usize> {
        if !(grid_top()..grid_bottom()).contains(&y) {
            return None;
        }
        hit(&self.cell_hits, x, y).filter(|&i| i < n)
    }

    /// Moves focus in the grid of `n` previews.
    fn move_focus(&mut self, action: Action, n: usize) {
        let i = self.focus;
        let to = match action {
            Action::Left if !i.is_multiple_of(COLS) => i - 1,
            Action::Right if i % COLS + 1 < COLS && i + 1 < n => i + 1,
            Action::Up if i >= COLS => i - COLS,
            Action::Down if i + COLS < n => i + COLS,
            // Down into a shorter last row lands on its last preview.
            Action::Down if (i / COLS + 1) * COLS < n => n - 1,
            _ => return,
        };
        self.focus = to;
        self.reveal = true;
    }

    /// Makes `list[i]` the Game's cover for good and goes back; if that can't be
    /// saved, says so over the picker.
    fn choose(&mut self, list: &[Candidate], i: usize, ctx: &mut Ctx) -> Transition {
        let Some(candidate) = list.get(i) else {
            return Transition::None;
        };
        if let Err(e) = ctx.artwork.choose(&ctx.library, &self.game, candidate) {
            eprintln!("panthalassa: can't keep the chosen Artwork: {e}");
            return Transition::Push(Box::new(Message::new(
                CHOOSE_FAILED_TITLE,
                "Panthalassa couldn't save the choice in its library. The Game keeps the artwork it had.",
            )));
        }
        ctx.revision += 1;
        Transition::Pop
    }

    /// Fits the scroll to the `n` previews before a draw: the focused one scrolled into view when asked
    /// or after a resize (`ui::h` changed), and no space left past the last row.
    fn fit_scroll(&mut self, n: usize) {
        let view = view_h();
        let resized = std::mem::replace(&mut self.scroll_h, ui::h()) != ui::h();
        if std::mem::take(&mut self.reveal) || resized {
            let row = (self.focus / COLS) as f32;
            self.scroll = scroll::keep_visible(self.scroll, row * PITCH, CELL_H, view);
        }
        self.scroll = scroll::clamp(self.scroll, content_h(n), view);
    }

    /// Draws the panel with its head, for `below` of space under it; returns the space's upper left
    /// corner.
    fn draw_panel(&mut self, gfx: &mut Gfx<'_>, ctx: &Ctx, look: Palette, below: f32) -> (f32, f32) {
        self.panel = desk::side(SIDE_HEAD + below + PAD_BELOW, ctx.behind.is_desk());
        bay::panel(gfx, self.panel, STEP, look.ink, look.paper);
        behind::side_head(gfx, ctx, look, self.panel, &self.game, "Choose a cover");
        (self.panel.x + PAD, grid_top())
    }

    fn draw_grid(&mut self, gfx: &mut Gfx<'_>, ctx: &Ctx, look: Palette, list: &[Candidate]) {
        self.fit_scroll(list.len());
        let view = content_h(list.len()).min(view_h());
        let (x, top) = self.draw_panel(gfx, ctx, look, view + CREDIT_H);
        let current = self.current(ctx, list);
        gfx.clip(Some(Rect::new(x, top, self.panel.w - 2.0 * PAD, view)));
        let first_row = (self.scroll / PITCH).floor() as usize;
        let last_row = ((self.scroll + view) / PITCH).ceil() as usize;
        let shown = list.iter().enumerate().take((last_row + 1) * COLS);
        for (i, candidate) in shown.skip(first_row * COLS) {
            let (row, col) = (i / COLS, i % COLS);
            let y = top + row as f32 * PITCH - self.scroll;
            let r = Rect::new(x + col as f32 * (CELL_W + GAP), y, CELL_W, CELL_H);
            let on = desk::plate(gfx, r, look, i == self.focus);
            let art = Rect::new(r.x + CELL_PAD, r.y + CELL_PAD, r.w - 2.0 * CELL_PAD, ART_H);
            let preview = ctx.artwork.preview(candidate);
            if !matches!(&preview, Art::Ready(_)) {
                gfx.fill_rect(art, on.ink.mix(on.paper, 0.86));
            }
            match &preview {
                Art::Ready(picture) => gfx.draw_picture(picture, art, 0.0),
                Art::Loading => {}
                Art::Placeholder => {
                    let style = words(22, Weight::SemiBold, on.ink);
                    let base = gfx.baseline(art.y, art.h, style);
                    gfx.text(art.x + art.w / 2.0, base, "No preview", style, Align::Centre);
                }
            }
            let word = if current == Some(i) { "In use" } else { "Use this" };
            let style = words(24, Weight::Bold, on.ink);
            let base = gfx.baseline(art.y + art.h + 4.0, 38.0, style);
            gfx.text(art.x, base, word, style, Align::Left);
            self.cell_hits.push((r, i));
        }
        gfx.clip(None);

        let candidate = &list[self.focus];
        let size = format!("{} × {}", candidate.width, candidate.height);
        let credit = match &candidate.author {
            Some(author) => format!("By {author}, {size}"),
            None => size,
        };
        let style = words(23, Weight::Medium, look.ink);
        let credit = ellipsize(&credit, self.panel.w - 2.0 * PAD, |s| gfx.measure(s, style));
        let base = gfx.baseline(top + view + 8.0, CREDIT_H - 8.0, style);
        gfx.text(x, base, &credit, style, Align::Left);
    }

    fn draw_notice(&mut self, gfx: &mut Gfx<'_>, ctx: &Ctx, look: Palette, notice: &Notice) {
        const LINE_H: f32 = 37.0;
        const TITLE_H: f32 = 44.0;
        let room = self.panel.w - 2.0 * PAD;
        let heading = names(34, look.ink);
        let body = words(27, Weight::Medium, look.ink);
        let titles = gfx.wrap(&notice.heading, heading, room);
        let lines = gfx.wrap(&notice.body, body, room);
        let below = titles.len() as f32 * TITLE_H + 10.0 + lines.len() as f32 * LINE_H + 10.0;
        let (x, mut y) = self.draw_panel(gfx, ctx, look, below);
        for line in &titles {
            let base = gfx.baseline(y, TITLE_H, heading);
            gfx.text(x, base, line, heading, Align::Left);
            y += TITLE_H;
        }
        y += 10.0;
        for line in &lines {
            let base = gfx.baseline(y, LINE_H, body);
            gfx.text(x, base, line, body, Align::Left);
            y += LINE_H;
        }
    }
}

impl Screen for ArtworkPicker {
    fn title(&self) -> &str {
        "Choose artwork"
    }

    fn is_modal(&self) -> bool {
        true
    }

    fn covers(&self) -> Covers {
        Covers::Side
    }

    fn handle(&mut self, input: Input, ctx: &mut Ctx) -> Transition {
        let list = self.list(ctx);
        let n = list.as_ref().map_or(0, |l| l.len());
        match input {
            Input::Action(Action::Back) | Input::Pointer(Pointer::Back) => return Transition::Pop,
            Input::Action(a @ (Action::Up | Action::Down | Action::Left | Action::Right)) => {
                self.move_focus(a, n)
            }
            Input::Action(Action::Confirm) => {
                if let Some(list) = list {
                    return self.choose(&list, self.focused(), ctx);
                }
            }
            Input::Pointer(Pointer::Click { x, y }) if !self.panel.contains(x, y) => return Transition::Pop,
            Input::Pointer(Pointer::Click { x, y }) => {
                if let (Some(i), Some(list)) = (self.grid_hit(x, y, n), list) {
                    return self.choose(&list, i, ctx);
                }
            }
            Input::Pointer(Pointer::Move { x, y }) => {
                if let Some(i) = self.grid_hit(x, y, n) {
                    self.focus = i;
                }
            }
            Input::Pointer(Pointer::Wheel { dy }) => {
                let to = self.scroll - dy * WHEEL_STEP;
                self.scroll = scroll::clamp(to, content_h(n), view_h());
            }
            _ => {}
        }
        Transition::None
    }

    fn draw(&mut self, gfx: &mut Gfx<'_>, ctx: &Ctx) {
        self.cell_hits.clear();
        let look = ctx.behind.look();
        match self.list(ctx) {
            Some(list) => self.draw_grid(gfx, ctx, look, &list),
            None => {
                if let Some(notice) = self.notice(ctx) {
                    self.draw_notice(gfx, ctx, look, &notice);
                }
            }
        }
    }

    fn hints(&self) -> Vec<Hint> {
        let mut hints = Vec::new();
        if self.choosable {
            hints.push(Hint::new(&[Action::Confirm], "Use"));
        }
        hints.push(Hint::new(&[Action::Back], "Back"));
        hints
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::artwork::tests::{Fake, settle, steamgriddb, unpaced};
    use crate::artwork::{Artwork, FetchError};
    use crate::config::ApiKey;
    use crate::library::FoundGame;
    use crate::library::db::{Library, SortOrder};
    use std::path::Path;

    /// Where the panel is in the tests that click on it.
    const PANEL: Rect = Rect::new(1170.0, 126.0, 690.0, 860.0);

    /// A Ctx over a library file in `dir` with the SNES Games "Alpha" and "Beta" (in that order),
    /// its Artwork fetched through `fake`, with an API key if `key`.
    fn world(dir: &Path, fake: &Fake, key: bool) -> (Ctx, Vec<GameRow>) {
        let mut library = Library::open(&dir.join("library.db")).unwrap();
        let found: Vec<_> = ["Alpha", "Beta"]
            .iter()
            .map(|title| FoundGame {
                system: "snes",
                rel_path: format!("snes/{title}.sfc"),
                title: (*title).to_owned(),
            })
            .collect();
        library.sync_system("snes", &found, 0).unwrap();
        let games = library.system_games("snes", SortOrder::AZ).unwrap();
        let mut ctx = Ctx::new(library, dir.join("Games"));
        let key = key.then(|| ApiKey::new("0123456789abcdef0123456789abcdef"));
        ctx.artwork = unpaced(Artwork::new(dir.join("artwork"), key, fake.fetch()));
        (ctx, games)
    }

    /// A Game that is in no library.
    fn alpha() -> GameRow {
        GameRow {
            id: 1,
            system: "snes".into(),
            rel_path: "snes/Alpha.sfc".into(),
            title: "Alpha".into(),
            search_title: "Alpha".into(),
            date_added: 0,
            last_played: None,
            playtime_secs: 0,
            favorite: false,
            release_date: None,
        }
    }

    /// The picker's covers once their lookup has arrived.
    fn settled(picker: &ArtworkPicker, ctx: &Ctx) -> Candidates {
        let ask = || picker.candidates(ctx);
        settle(&ctx.artwork, &ctx.library, ask, |c| {
            matches!(c, Candidates::Loading)
        })
    }

    fn listed(picker: &ArtworkPicker, ctx: &Ctx) -> Arc<[Candidate]> {
        match settled(picker, ctx) {
            Candidates::Ready(list) => list,
            other => panic!("no candidates: {other:?}"),
        }
    }

    fn ids(picker: &ArtworkPicker, ctx: &Ctx) -> Vec<u64> {
        listed(picker, ctx).iter().map(|c| c.id).collect()
    }

    fn act(picker: &mut ArtworkPicker, ctx: &mut Ctx, action: Action) -> Transition {
        picker.handle(Input::Action(action), ctx)
    }

    /// Waits until `game`'s own cover has been looked up: for Alpha, SteamGridDB's top cover (7)
    /// is then current.
    fn cover_shown(ctx: &Ctx, game: &GameRow) -> Art {
        let ask = || ctx.artwork.cover(&ctx.library, game);
        settle(&ctx.artwork, &ctx.library, ask, |a| matches!(a, Art::Loading))
    }

    #[test]
    fn picker_marks_the_current_one_and_starts_on_it() {
        let dir = tempfile::tempdir().unwrap();
        let fake = steamgriddb();
        let (mut ctx, games) = world(dir.path(), &fake, true);
        let alpha = &games[0];
        cover_shown(&ctx, alpha);
        let list = listed(&ArtworkPicker::new(alpha.clone()), &ctx);
        let picker = ArtworkPicker::new(alpha.clone());
        assert_eq!(
            picker.current(&ctx, &list),
            Some(0),
            "the top one, picked automatically"
        );

        ctx.artwork.choose(&ctx.library, alpha, &list[1]).unwrap();
        let mut picker = ArtworkPicker::new(alpha.clone());
        assert_eq!(picker.current(&ctx, &list), Some(1));
        act(&mut picker, &mut ctx, Action::Up);
        assert_eq!(picker.focused(), 1, "focus starts on the current one");
    }

    #[test]
    fn picker_choice_persists_across_a_fresh_service_and_goes_back() {
        let dir = tempfile::tempdir().unwrap();
        let fake = steamgriddb();
        let (mut ctx, games) = world(dir.path(), &fake, true);
        let alpha = games[0].clone();
        cover_shown(&ctx, &alpha);
        let mut picker = ArtworkPicker::new(alpha.clone());
        assert_eq!(ids(&picker, &ctx), [7, 8]);
        act(&mut picker, &mut ctx, Action::Right);
        assert_eq!(picker.focused(), 1);
        assert_eq!(picker.hints()[0], Hint::new(&[Action::Confirm], "Use"));
        let revision = ctx.revision;
        assert!(matches!(
            act(&mut picker, &mut ctx, Action::Confirm),
            Transition::Pop
        ));
        assert!(ctx.revision > revision, "screens reload");
        assert_eq!(ctx.artwork.chosen(&ctx.library, &alpha, Kind::Cover), Some(8));
        drop(ctx);

        let fake = steamgriddb();
        let (ctx, games) = world(dir.path(), &fake, true);
        assert_eq!(ctx.artwork.chosen(&ctx.library, &games[0], Kind::Cover), Some(8));
        match cover_shown(&ctx, &games[0]) {
            Art::Ready(picture) => assert_eq!((picture.width, picture.height), (342, 482)),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn picker_choice_that_cannot_be_saved_says_so_and_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let fake = steamgriddb();
        let (mut ctx, games) = world(dir.path(), &fake, true);
        let alpha = games[0].clone();
        cover_shown(&ctx, &alpha);
        let before = ctx.library.artwork(alpha.id).unwrap();
        let mut picker = ArtworkPicker::new(alpha.clone());
        assert_eq!(ids(&picker, &ctx), [7, 8]);
        // Every save of a record fails.
        rusqlite::Connection::open(dir.path().join("library.db"))
            .unwrap()
            .execute_batch(
                "CREATE TRIGGER no_artwork BEFORE UPDATE OF artwork ON games \
                 BEGIN SELECT RAISE(ABORT, 'read-only'); END;",
            )
            .unwrap();
        act(&mut picker, &mut ctx, Action::Right);
        let revision = ctx.revision;
        match act(&mut picker, &mut ctx, Action::Confirm) {
            Transition::Push(message) => assert_eq!(message.title(), CHOOSE_FAILED_TITLE),
            _ => panic!("expected a Message"),
        }
        assert_eq!(ctx.revision, revision, "nothing to reload");
        assert_eq!(ctx.library.artwork(alpha.id).unwrap(), before);
        assert_eq!(ctx.artwork.chosen(&ctx.library, &alpha, Kind::Cover), Some(7));
    }

    #[test]
    fn picker_click_on_a_preview_chooses_it() {
        let dir = tempfile::tempdir().unwrap();
        let fake = steamgriddb();
        let (mut ctx, games) = world(dir.path(), &fake, true);
        let mut picker = ArtworkPicker::new(games[0].clone());
        assert_eq!(ids(&picker, &ctx), [7, 8]);
        picker.panel = PANEL;
        picker.cell_hits = vec![(Rect::new(PANEL.x, 340.0, 400.0, 700.0), 1)];
        let below = Input::Pointer(Pointer::Click {
            x: PANEL.x + 10.0,
            y: grid_bottom() + 5.0,
        });
        assert!(
            matches!(picker.handle(below, &mut ctx), Transition::None),
            "scrolled out of the grid"
        );
        let at = Input::Pointer(Pointer::Click {
            x: PANEL.x + 10.0,
            y: 350.0,
        });
        assert!(matches!(picker.handle(at, &mut ctx), Transition::Pop));
        assert_eq!(ctx.artwork.chosen(&ctx.library, &games[0], Kind::Cover), Some(8));
    }

    #[test]
    fn picker_back_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let fake = steamgriddb();
        let (mut ctx, games) = world(dir.path(), &fake, true);
        let alpha = &games[0];
        cover_shown(&ctx, alpha);
        let before = ctx.library.artwork(alpha.id).unwrap();
        let revision = ctx.revision;
        for back in [
            Input::Action(Action::Back),
            Input::Pointer(Pointer::Back),
            Input::Pointer(Pointer::Click {
                x: PANEL.x - 1.0,
                y: 500.0,
            }),
        ] {
            let mut picker = ArtworkPicker::new(alpha.clone());
            ids(&picker, &ctx);
            act(&mut picker, &mut ctx, Action::Right);
            assert!(
                matches!(picker.handle(back, &mut ctx), Transition::Pop),
                "{back:?}"
            );
        }
        assert_eq!(ctx.revision, revision);
        assert_eq!(ctx.library.artwork(alpha.id).unwrap(), before);
        assert_eq!(ctx.artwork.chosen(&ctx.library, alpha, Kind::Cover), Some(7));
    }

    #[test]
    fn picker_focus_moves_in_the_grid_and_stops_at_its_edges() {
        let mut picker = ArtworkPicker::new(alpha());
        // Eight covers: rows of three, three and two.
        let mut moves = |action, want| {
            picker.move_focus(action, 8);
            assert_eq!(picker.focused(), want, "{action:?}");
        };
        moves(Action::Left, 0);
        moves(Action::Up, 0);
        moves(Action::Right, 1);
        moves(Action::Right, 2);
        moves(Action::Right, 2);
        moves(Action::Down, 5);
        moves(Action::Down, 7);
        moves(Action::Down, 7);
        moves(Action::Up, 4);
        moves(Action::Left, 3);
        moves(Action::Left, 3);
    }

    /// The notice the picker shows for Alpha's covers through `fake` once settled, how many
    /// requests that made, and the hints.
    fn notice_for(fake: &Fake, key: bool) -> (Notice, usize, Vec<Hint>) {
        let dir = tempfile::tempdir().unwrap();
        let (mut ctx, games) = world(dir.path(), fake, key);
        let mut picker = ArtworkPicker::new(games[0].clone());
        settled(&picker, &ctx);
        assert!(matches!(
            act(&mut picker, &mut ctx, Action::Confirm),
            Transition::None
        ));
        let notice = picker.notice(&ctx).expect("a notice");
        (notice, fake.calls(), picker.hints())
    }

    #[test]
    fn picker_reopened_after_a_list_failed_to_arrive_asks_again() {
        let dir = tempfile::tempdir().unwrap();
        let fake = steamgriddb();
        let search = "https://www.steamgriddb.com/api/v2/search/";
        fake.route_first(search, Err(FetchError::Connect));
        let (ctx, games) = world(dir.path(), &fake, true);
        let picker = ArtworkPicker::new(games[0].clone());
        assert!(matches!(
            settled(&picker, &ctx),
            Candidates::Unavailable(Reason::Failed)
        ));

        // Back online: the open picker keeps its answer, a reopened one asks again.
        fake.unroute(search);
        let calls = fake.calls();
        assert!(matches!(
            picker.candidates(&ctx),
            Candidates::Unavailable(Reason::Failed)
        ));
        assert_eq!(fake.calls(), calls);
        let reopened = ArtworkPicker::new(games[0].clone());
        assert_eq!(ids(&reopened, &ctx), [7, 8]);
    }

    #[test]
    fn picker_says_why_there_is_nothing_to_choose() {
        let (no_key, calls, hints) = notice_for(&steamgriddb(), false);
        assert!(no_key.heading.contains("SteamGridDB API key"), "{no_key:?}");
        assert!(
            no_key.body.contains("~/.config/panthalassa/secrets.toml"),
            "{no_key:?}"
        );
        assert_eq!(calls, 0, "no key, no requests");
        assert!(!hints.iter().any(|h| h.text == "Choose"), "nothing to choose");
        let off = Ctx::empty();
        assert_eq!(
            ArtworkPicker::new(alpha()).notice(&off),
            Some(no_key),
            "Artwork off says the same"
        );

        let fake = Fake::new();
        fake.api("/search/autocomplete/Alpha", "[]");
        let (no_match, ..) = notice_for(&fake, true);
        assert_eq!(no_match.heading, "SteamGridDB has no match for “Alpha”");

        let fake = Fake::new();
        fake.route("https://www.steamgriddb.com/", Err(FetchError::Connect));
        let (failed, ..) = notice_for(&fake, true);
        assert_eq!(failed.heading, "Couldn't reach SteamGridDB");
        assert!(
            failed.body.contains("open Choose artwork again") && failed.body.contains("restart Panthalassa"),
            "reopening tries again; once requests have stopped for the run, a restart does: {failed:?}"
        );

        let fake = steamgriddb();
        fake.route_first(
            "https://www.steamgriddb.com/api/v2/grids/game/50?",
            Ok(br#"{"success":true,"data":[]}"#.to_vec()),
        );
        let dir = tempfile::tempdir().unwrap();
        let (ctx, games) = world(dir.path(), &fake, true);
        let picker = ArtworkPicker::new(games[1].clone());
        assert!(matches!(settled(&picker, &ctx), Candidates::Ready(list) if list.is_empty()));
        let none = picker.notice(&ctx).unwrap();
        assert_eq!(none.heading, "SteamGridDB has no covers for this Game");
    }

    #[test]
    fn on_a_taller_canvas_the_grid_reaches_further_down_and_a_resize_refits_it() {
        let mut picker = ArtworkPicker::new(alpha());
        picker.cell_hits = vec![(Rect::new(1200.0, 900.0, 200.0, 200.0), 0)];
        assert_eq!(picker.grid_hit(1210.0, 1000.0, 1), None, "under the grid");
        // 30 covers in 10 rows, the last focused.
        picker.focus = 29;
        picker.reveal = true;
        picker.fit_scroll(30);
        let end = content_h(30) - view_h();
        assert_eq!(picker.scroll, end);
        ui::with_h(1200.0, || {
            assert_eq!(picker.grid_hit(1210.0, 1000.0, 1), Some(0));
            picker.fit_scroll(30);
            assert_eq!(picker.scroll, end - 120.0, "no space left under the last row");
        });
        picker.scroll = 0.0;
        picker.fit_scroll(30);
        assert_eq!(picker.scroll, end, "a resize scrolls the focused cover into view");
        picker.scroll = 0.0;
        picker.fit_scroll(30);
        assert_eq!(
            picker.scroll, 0.0,
            "an unchanged height leaves a wheeled scroll alone"
        );
    }
}
