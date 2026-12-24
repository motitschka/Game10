//! Settings (FR-SET-1), after `settings` in `design/panthalassa/32-checker-bay-screens.js`: the
//! sections down the left, the focused section's rows beside them, and the shark, whose handheld shows
//! what the focused row is about. Up and Down move within a
//! column; Right or Confirm goes from a section into its rows, Left or Back goes back (Back alone
//! where Left moves the row, as on Home's), and Back on the sections leaves Settings. Each section lives in its own file as a [`Section`], so this file
//! only knows the focus, the layout and the mouse.

mod about;
mod artwork;
pub(super) mod bios;
mod controls;
mod cores;
mod display;
mod games_root;
mod hidden;
mod home;
pub mod library;

use std::borrow::Cow;

use crate::ctx::Ctx;
use crate::screens::behind::{self, Shown};
use crate::ui::anim::{Eased, SCROLL_TAU};
use crate::ui::bay::{MARGIN, Palette, words};
use crate::ui::desk::{self, ROW_GAP, ROW_H, SUB_H, Words};
use crate::ui::gfx::{Align, Gfx};
use crate::ui::input::{Action, Input, Pointer};
use crate::ui::lcd::{Icon, Lcd};
use crate::ui::nav::{Entry, Hint, Screen, Transition};
use crate::ui::scroll;
use crate::ui::text::Weight;
use crate::ui::{Rect, hit};

/// The first section and the first row.
const TOP: f32 = desk::TOP + 94.0;
const SECTION_PITCH: f32 = 64.0;
const SECTION_W: f32 = 260.0;
const SECTION_H: f32 = 58.0;
const SECTION_PAD: f32 = 26.0;
/// Left edge of the rows column.
const RX: f32 = MARGIN + 280.0;
const RW: f32 = desk::LEFT + desk::WIDTH - RX;
/// Extra space above a danger row, which stands apart from the rest.
const DANGER_GAP: f32 = 24.0;
/// Space above the first row of a group, for its heading.
const GROUP_H: f32 = 52.0;
/// How far a wheel notch scrolls the rows.
const WHEEL_STEP: f32 = 96.0;

/// One row of a section, as it is now.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub label: &'static str,
    /// Right-aligned, e.g. a path or a count.
    pub value: Option<String>,
    /// Whether the value is a warning, drawn in red.
    pub warn: bool,
    /// A smaller line under the label.
    pub sub: Option<Cow<'static, str>>,
    /// Over how many lines `sub` may go.
    pub sub_lines: usize,
    /// How much of it is done, from 0 to 1, while it is on its way: a download.
    pub part: Option<f32>,
    /// What the shark's handheld shows while the row has the focus, if not what the section's does.
    pub lcd: Option<Lcd>,
    /// Whether it opens a sub-list, shown with a "›".
    pub opens: bool,
    /// A destructive action, set apart below the others.
    pub danger: bool,
    /// What Confirm does, for the hint bar.
    pub verb: &'static str,
    /// Confirm does nothing on it, so the hint bar names no verb.
    pub inert: bool,
    /// Whether `value` is a cycled choice, drawn between two arrows instead of a plain
    /// right-aligned value; its hint is "← →" Change rather than a Confirm verb.
    pub choice: bool,
    /// The heading of the group of rows this one starts, drawn above it, e.g. Display's "Screens".
    pub group: Option<&'static str>,
    /// Whether Left and Right move the row up and down its list, as on Home's Shelves: its hints
    /// add "← →" Move.
    pub moves: bool,
}

impl Row {
    pub fn new(label: &'static str) -> Row {
        Row {
            label,
            value: None,
            warn: false,
            sub: None,
            sub_lines: 1,
            part: None,
            lcd: None,
            opens: false,
            danger: false,
            verb: "Open",
            inert: false,
            choice: false,
            group: None,
            moves: false,
        }
    }

    /// Starts a group of rows headed `name`, set apart from the rows above.
    pub fn group(self, name: &'static str) -> Row {
        Row {
            group: Some(name),
            ..self
        }
    }

    pub fn value(self, value: impl Into<String>) -> Row {
        Row {
            value: Some(value.into()),
            ..self
        }
    }

    pub fn warn(self) -> Row {
        Row { warn: true, ..self }
    }

    pub fn sub(self, sub: impl Into<Cow<'static, str>>) -> Row {
        Row {
            sub: Some(sub.into()),
            ..self
        }
    }

    /// Lets the line under the label go over `n` lines.
    pub fn sub_lines(self, n: usize) -> Row {
        Row { sub_lines: n, ..self }
    }

    /// Shows it `part` of the way done, if it is on its way.
    pub fn part(self, part: Option<f32>) -> Row {
        Row { part, ..self }
    }

    /// Has the shark's handheld show `lcd` while the row has the focus.
    pub fn lcd(self, lcd: Lcd) -> Row {
        Row {
            lcd: Some(lcd),
            ..self
        }
    }

    pub fn opens(self) -> Row {
        Row { opens: true, ..self }
    }

    pub fn danger(self) -> Row {
        Row { danger: true, ..self }
    }

    pub fn verb(self, verb: &'static str) -> Row {
        Row { verb, ..self }
    }

    pub fn inert(self) -> Row {
        Row { inert: true, ..self }
    }

    /// Marks the row as one Left and Right move up and down its list.
    pub fn moves(self) -> Row {
        Row { moves: true, ..self }
    }

    /// Marks `value` as a cycled choice, drawn between two arrows instead of a plain right-aligned value.
    pub fn choice(self, value: impl Into<String>) -> Row {
        Row {
            value: Some(value.into()),
            choice: true,
            ..self
        }
    }
}

/// One section of Settings. A section with no rows (About) only shows text and can't be entered.
pub trait Section {
    fn name(&self) -> &'static str;
    /// Its rows as they are now. Called every frame and before every input, so it should be cheap.
    fn rows(&mut self, _ctx: &Ctx) -> Vec<Row> {
        Vec::new()
    }
    /// Confirm, or a click on the focused row, on row `i`.
    fn confirm(&mut self, _i: usize, _ctx: &mut Ctx) -> Transition {
        Transition::None
    }
    /// Input while row `i` has the focus, before Settings' own handling: a choice row takes Left
    /// and Right, say. `None` leaves the input to Settings.
    fn handle(&mut self, _i: usize, _input: Input, _ctx: &mut Ctx) -> Option<Transition> {
        None
    }
    /// The row the focus follows to after [`Section::handle`] moved the focused row in the list.
    fn moved_to(&mut self) -> Option<usize> {
        None
    }
    /// What the shark's handheld shows for the section.
    fn lcd(&self, _ctx: &Ctx) -> Lcd {
        Lcd::icon(Icon::Fin, self.name(), "")
    }
    /// What a section without rows shows in `r`, the rows column.
    fn draw_body(&mut self, _gfx: &mut Gfx<'_>, _ctx: &Ctx, _r: Rect, _look: Palette) {}
    /// Called when the section gets the focus, so it re-checks what it shows.
    fn shown(&mut self, _ctx: &Ctx) {}
    /// Called once a frame for every section, focused or not, so a download goes on meanwhile.
    fn tick(&mut self, _ctx: &mut Ctx) {}
    /// Whether it has work going that closing Settings would cancel: a Core download.
    fn working(&self) -> bool {
        false
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Sections,
    Rows,
}

pub struct Settings {
    sections: Vec<Box<dyn Section>>,
    section: usize,
    row: usize,
    focus: Focus,
    /// The focused section's rows as last read, for the hints and the mouse.
    rows: Vec<Row>,
    /// How far the rows are scrolled.
    scroll: Eased,
    /// Scroll the focused row into view on the next draw.
    reveal: bool,
    /// The canvas height the rows were last drawn at.
    scroll_h: f32,
    /// The ‹ and › of the focused section's choice rows as last drawn, with their row and the
    /// action they stand for (FR-UI-1).
    arrows: Vec<(Rect, (usize, Action))>,
    /// Where the pointer last moved to, so a move event that didn't move it focuses nothing.
    pointer: Option<(f32, f32)>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings::new()
    }
}

impl Settings {
    pub fn new() -> Settings {
        Settings::with_sections(vec![
            Box::new(library::Library::default()),
            Box::new(artwork::Artwork),
            Box::new(bios::Bios::default()),
            Box::new(cores::Cores::default()),
            Box::new(controls::Controls),
            Box::new(home::Home::default()),
            Box::new(display::Display),
            Box::new(about::About),
        ])
    }

    fn with_sections(sections: Vec<Box<dyn Section>>) -> Settings {
        Settings {
            sections,
            section: 0,
            row: 0,
            focus: Focus::Sections,
            rows: Vec::new(),
            scroll: Eased::new(0.0),
            reveal: false,
            scroll_h: crate::ui::h(),
            arrows: Vec::new(),
            pointer: None,
        }
    }

    pub fn focus(&self) -> Focus {
        self.focus
    }

    /// The focused section's name.
    pub fn section(&self) -> &'static str {
        self.sections[self.section].name()
    }

    /// The focused row's index within its section.
    pub fn row(&self) -> usize {
        self.row
    }

    /// Re-reads the focused section's rows and keeps the focus on one that exists.
    fn refresh(&mut self, ctx: &Ctx) {
        self.rows = self.sections[self.section].rows(ctx);
        self.row = self.row.min(self.rows.len().saturating_sub(1));
        if self.rows.is_empty() {
            self.focus = Focus::Sections;
        }
    }

    fn focus_section(&mut self, i: usize, ctx: &Ctx) {
        if i != self.section {
            self.section = i;
            self.row = 0;
            self.arrows.clear();
            self.scroll.jump(0.0);
            self.sections[i].shown(ctx);
        }
        self.focus = Focus::Sections;
        self.refresh(ctx);
    }

    /// Moves the focus into the focused section's first row, if it has rows.
    fn enter(&mut self) {
        if !self.rows.is_empty() {
            self.focus = Focus::Rows;
            self.row = 0;
            self.reveal = true;
        }
    }

    fn move_row(&mut self, dir: isize) {
        let last = self.rows.len().saturating_sub(1) as isize;
        self.row = (self.row as isize + dir).clamp(0, last) as usize;
        self.reveal = true;
    }

    /// A click on a section focuses it, and one on the focused section enters it. A click on a
    /// row acts on it once it has the focus: as the pointer over a row focuses it, a mouse's click
    /// acts on the row it lands on, like a button. A choice row's ‹ and › step it back and forward
    /// (FR-UI-1).
    fn click(&mut self, x: f32, y: f32, ctx: &mut Ctx) -> Transition {
        let sections: Vec<_> = (0..self.sections.len()).map(|i| (section_rect(i), i)).collect();
        if let Some(i) = hit(&sections, x, y) {
            if i == self.section && self.focus == Focus::Sections {
                self.enter();
            } else {
                self.focus_section(i, ctx);
            }
        } else if let Some((i, action)) = hit(&self.arrows, x, y) {
            // A choice row's ‹ or › steps it at once, focused or not (FR-UI-1).
            self.focus = Focus::Rows;
            self.row = i;
            let step = self.sections[self.section].handle(i, Input::Action(action), ctx);
            return step.unwrap_or(Transition::None);
        } else if let Some(i) = hit(&self.placed(), x, y) {
            if i == self.row && self.focus == Focus::Rows {
                return self.sections[self.section].confirm(i, ctx);
            }
            self.focus = Focus::Rows;
            self.row = i;
        }
        Transition::None
    }

    /// The pointer moved over a row focuses it, as in lists elsewhere. A move to where the pointer
    /// already was focuses nothing, so the focus the keyboard moved stays until the pointer moves.
    fn hover(&mut self, x: f32, y: f32) {
        if self.pointer.replace((x, y)) == Some((x, y)) {
            return;
        }
        if let Some(i) = hit(&self.placed(), x, y) {
            self.focus = Focus::Rows;
            self.row = i;
        }
    }

    /// Where the rows that show are now, with their index.
    fn placed(&self) -> Vec<(Rect, usize)> {
        let (top, bottom) = (TOP, desk::bottom());
        row_rects(&self.rows)
            .into_iter()
            .map(|(r, i)| (r.y - self.scroll.value(), r, i))
            .filter(|&(y, r, _)| y + r.h > top && y < bottom)
            .map(|(y, r, i)| {
                let (from, to) = (y.max(top), (y + r.h).min(bottom));
                (Rect::new(r.x, from, r.w, to - from), i)
            })
            .collect()
    }

    /// Fits the scroll to the rows before a draw: the focused one brought into view when asked or after
    /// a resize, and no space left past the last one.
    fn fit_scroll(&mut self, ctx: &Ctx) {
        let rects = row_rects(&self.rows);
        let view = desk::bottom() - TOP;
        let content = rects.last().map_or(0.0, |(r, _)| r.y + r.h - TOP);
        let resized = std::mem::replace(&mut self.scroll_h, crate::ui::h()) != crate::ui::h();
        let mut to = self.scroll.target();
        if let Some(&(r, _)) = rects.get(self.row)
            && (std::mem::take(&mut self.reveal) || resized)
        {
            // A group's heading comes into view with its first row.
            let head = self.rows[self.row].group.map_or(0.0, |_| GROUP_H);
            to = scroll::keep_visible(to, r.y - TOP - head, r.h + head, view);
        }
        self.scroll.set(scroll::clamp(to, content, view));
        self.scroll.step(ctx.animate, SCROLL_TAU);
    }

    /// What the shark's handheld shows, and where what has the focus is, for its eyes.
    fn shown(&self, ctx: &Ctx) -> (Lcd, (f32, f32)) {
        let middle = |r: Rect| (r.x + r.w / 2.0, r.y + r.h / 2.0);
        let section = &self.sections[self.section];
        if self.focus == Focus::Sections {
            return (section.lcd(ctx), middle(section_rect(self.section)));
        }
        let lcd = self.rows.get(self.row).and_then(|row| row.lcd.clone());
        let at = self.placed().into_iter().find(|&(_, i)| i == self.row);
        (
            lcd.unwrap_or_else(|| section.lcd(ctx)),
            at.map_or((RX, TOP), |(r, _)| middle(r)),
        )
    }

    fn draw_sections(&self, gfx: &mut Gfx<'_>, look: Palette) {
        for (i, section) in self.sections.iter().enumerate() {
            let r = section_rect(i);
            let on = i == self.section;
            let style = words(28, Weight::Bold, look.ink);
            let ink = if on {
                let w = gfx.measure(section.name(), style).round() + 2.0 * SECTION_PAD;
                desk::plate(gfx, Rect { w, ..r }, look, self.focus == Focus::Sections).ink
            } else {
                look.ink
            };
            let base = gfx.baseline(r.y, r.h, style);
            let style = words(28, Weight::Bold, ink);
            gfx.text(r.x + SECTION_PAD, base, section.name(), style, Align::Left);
        }
    }

    fn draw_rows(&mut self, gfx: &mut Gfx<'_>, look: Palette) {
        // The corners of what is above and below still show a little.
        const REACH: f32 = 6.0;
        let (top, bottom) = (TOP - REACH, desk::bottom() + REACH);
        gfx.clip(Some(Rect::new(RX - REACH, top, RW + 2.0 * REACH, bottom - top)));
        for (row, (r, i)) in self.rows.iter().zip(row_rects(&self.rows)) {
            let y = r.y - self.scroll.value();
            let r = Rect { y, ..r };
            if r.y + r.h < top || r.y - GROUP_H > bottom {
                continue;
            }
            if let Some(name) = row.group {
                let style = words(26, Weight::Bold, look.ink);
                let base = gfx.baseline(r.y - GROUP_H + 4.0, GROUP_H - 8.0, style);
                gfx.text(r.x + 8.0, base, name, style, Align::Left);
            }
            let chosen = self.focus == Focus::Rows && i == self.row;
            let on = desk::plate(gfx, r, look, chosen);
            let words = Words {
                name: row.label,
                sub: row.sub.as_deref().unwrap_or_default(),
                sub_lines: row.sub_lines,
                value: row.value.as_deref().unwrap_or_default(),
                warn: row.warn && !chosen,
                steps: row.choice,
                opens: row.opens,
            };
            if let Some((back, on)) = desk::row_words(gfx, r, on, words) {
                self.arrows.push((back, (i, Action::Left)));
                self.arrows.push((on, (i, Action::Right)));
            }
            if let Some(part) = row.part {
                desk::done(gfx, r, part);
            }
        }
        gfx.clip(None);
    }
}

/// Where section `i` is drawn.
fn section_rect(i: usize) -> Rect {
    Rect::new(MARGIN, TOP + i as f32 * SECTION_PITCH, SECTION_W, SECTION_H)
}

/// Where each row is drawn, with its index.
fn row_rects(rows: &[Row]) -> Vec<(Rect, usize)> {
    let mut y = TOP;
    let mut rects = Vec::with_capacity(rows.len());
    for (i, row) in rows.iter().enumerate() {
        if row.danger && i > 0 {
            y += DANGER_GAP;
        }
        if row.group.is_some() {
            y += GROUP_H;
        }
        let h = ROW_H + row.sub_lines.saturating_sub(1) as f32 * SUB_H;
        rects.push((Rect::new(RX, y, RW, h), i));
        y += h + ROW_GAP;
    }
    rects
}

impl Screen for Settings {
    fn title(&self) -> &str {
        "Settings"
    }

    fn handle(&mut self, input: Input, ctx: &mut Ctx) -> Transition {
        self.refresh(ctx);
        if self.focus == Focus::Rows
            && let Some(transition) = self.sections[self.section].handle(self.row, input, ctx)
        {
            if let Some(row) = self.sections[self.section].moved_to() {
                self.row = row;
                self.reveal = true;
                self.refresh(ctx);
            }
            return transition;
        }
        match (self.focus, input) {
            (Focus::Sections, Input::Action(Action::Up)) => {
                self.focus_section(self.section.saturating_sub(1), ctx)
            }
            (Focus::Sections, Input::Action(Action::Down)) => {
                self.focus_section((self.section + 1).min(self.sections.len() - 1), ctx)
            }
            (Focus::Sections, Input::Action(Action::Right | Action::Confirm)) => self.enter(),
            (Focus::Sections, Input::Action(Action::Back)) => return Transition::Pop,
            (Focus::Rows, Input::Action(Action::Up)) => self.move_row(-1),
            (Focus::Rows, Input::Action(Action::Down)) => self.move_row(1),
            (Focus::Rows, Input::Action(Action::Left | Action::Back)) => self.focus = Focus::Sections,
            (Focus::Rows, Input::Action(Action::Confirm)) => {
                return self.sections[self.section].confirm(self.row, ctx);
            }
            (_, Input::Pointer(Pointer::Click { x, y })) => return self.click(x, y, ctx),
            (_, Input::Pointer(Pointer::Move { x, y })) => self.hover(x, y),
            (_, Input::Pointer(Pointer::Wheel { dy })) => {
                // As far as there are rows: the next draw sees to that.
                self.scroll.set(self.scroll.target() - dy * WHEEL_STEP);
            }
            _ => {}
        }
        Transition::None
    }

    fn draw(&mut self, gfx: &mut Gfx<'_>, ctx: &Ctx) {
        self.refresh(ctx);
        self.fit_scroll(ctx);
        let (lcd, at) = self.shown(ctx);
        let shown = Shown::Lcd(lcd);
        let moment = ctx.behind.desk(ctx, &shown, at);
        behind::draw_desk(gfx, ctx, &moment.frame, &shown);
        let look = moment.look;
        self.arrows.clear();
        gfx.with_layer(moment.words, |gfx| {
            desk::heading(gfx, look, "Settings", desk::WIDTH);
            self.draw_sections(gfx, look);
            if self.rows.is_empty() {
                let r = Rect::new(RX, TOP, RW, desk::bottom() - TOP);
                self.sections[self.section].draw_body(gfx, ctx, r, look);
            } else {
                self.draw_rows(gfx, look);
            }
        });
    }

    fn tick(&mut self, ctx: &mut Ctx) -> Transition {
        self.tick_covered(ctx);
        Transition::None
    }

    /// Ticks every section, so a Core download keeps progressing while something covers Settings,
    /// as it does while Settings is the top screen.
    fn tick_covered(&mut self, ctx: &mut Ctx) {
        for section in &mut self.sections {
            section.tick(ctx);
        }
    }

    fn working(&self) -> bool {
        self.sections.iter().any(|s| s.working())
    }

    fn hints(&self) -> Vec<Hint> {
        let back = Hint::new(&[Action::Back], "Back");
        let focused = (self.focus == Focus::Rows)
            .then(|| self.rows.get(self.row))
            .flatten();
        if focused.is_some_and(|r| r.choice) {
            return vec![Hint::new(&[Action::Left, Action::Right], "Change"), back];
        }
        if let Some(row) = focused.filter(|r| r.moves) {
            return vec![
                Hint::new(&[Action::Confirm], row.verb),
                Hint::new(&[Action::Left, Action::Right], "Move"),
                back,
            ];
        }
        let verb = match self.focus {
            Focus::Sections => (!self.rows.is_empty()).then_some("Open"),
            Focus::Rows => focused.filter(|r| !r.inert).map(|r| r.verb),
        };
        match verb {
            Some(verb) => vec![Hint::new(&[Action::Confirm], verb), back],
            None => vec![back],
        }
    }

    fn entry(&self) -> Option<Entry> {
        Some(Entry::Settings)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// A section with `n` rows that logs what reaches it.
    struct Fake {
        name: &'static str,
        n: usize,
        log: Rc<RefCell<Vec<String>>>,
    }

    impl Section for Fake {
        fn name(&self) -> &'static str {
            self.name
        }

        fn rows(&mut self, _: &Ctx) -> Vec<Row> {
            (0..self.n).map(|_| Row::new("Row").verb("Do")).collect()
        }

        fn confirm(&mut self, i: usize, _: &mut Ctx) -> Transition {
            self.log.borrow_mut().push(format!("confirm {i}"));
            Transition::None
        }

        fn handle(&mut self, i: usize, input: Input, _: &mut Ctx) -> Option<Transition> {
            let Input::Action(Action::Right) = input else {
                return None;
            };
            self.log.borrow_mut().push(format!("right {i}"));
            Some(Transition::None)
        }
    }

    /// Settings with a section of three rows, an empty one and one of two rows.
    fn settings() -> (Settings, Rc<RefCell<Vec<String>>>) {
        let log = Rc::new(RefCell::new(Vec::new()));
        let fake = |name, n| -> Box<dyn Section> {
            Box::new(Fake {
                name,
                n,
                log: log.clone(),
            })
        };
        let s = Settings::with_sections(vec![fake("A", 3), fake("Empty", 0), fake("B", 2)]);
        (s, log)
    }

    fn act(s: &mut Settings, ctx: &mut Ctx, action: Action) -> Transition {
        s.handle(Input::Action(action), ctx)
    }

    fn click(s: &mut Settings, ctx: &mut Ctx, r: Rect) -> Transition {
        let (x, y) = (r.x + 10.0, r.y + 10.0);
        s.handle(Input::Pointer(Pointer::Click { x, y }), ctx)
    }

    fn at(s: &Settings) -> (Focus, &'static str, usize) {
        (s.focus(), s.section(), s.row())
    }

    #[test]
    fn the_sections_are_in_order_and_the_screen_is_the_settings_entry() {
        let s = Settings::new();
        let names: Vec<_> = s.sections.iter().map(|s| s.name()).collect();
        assert_eq!(
            names,
            [
                "Library", "Artwork", "BIOS", "Cores", "Controls", "Home", "Display", "About"
            ]
        );
        assert_eq!((s.title(), s.entry()), ("Settings", Some(Entry::Settings)));
    }

    #[test]
    fn up_and_down_move_through_the_sections_and_stop_at_the_ends() {
        let (mut s, _) = settings();
        let ctx = &mut Ctx::empty();
        act(&mut s, ctx, Action::Up);
        assert_eq!(at(&s), (Focus::Sections, "A", 0));
        act(&mut s, ctx, Action::Down);
        assert_eq!(s.section(), "Empty");
        act(&mut s, ctx, Action::Down);
        act(&mut s, ctx, Action::Down);
        assert_eq!(s.section(), "B");
    }

    #[test]
    fn right_or_confirm_enters_a_section_and_left_or_back_returns_to_it() {
        for enter in [Action::Right, Action::Confirm] {
            for leave in [Action::Left, Action::Back] {
                let (mut s, log) = settings();
                let ctx = &mut Ctx::empty();
                act(&mut s, ctx, enter);
                assert_eq!(at(&s), (Focus::Rows, "A", 0));
                act(&mut s, ctx, Action::Down);
                act(&mut s, ctx, Action::Down);
                act(&mut s, ctx, Action::Down);
                assert_eq!(s.row(), 2, "stops at the last row");
                act(&mut s, ctx, Action::Up);
                assert_eq!(s.row(), 1);
                assert!(matches!(act(&mut s, ctx, leave), Transition::None));
                assert_eq!(at(&s), (Focus::Sections, "A", 1), "the section stays focused");
                assert!(log.borrow().is_empty(), "nothing acted");
            }
        }
    }

    #[test]
    fn back_on_the_sections_leaves_settings() {
        let (mut s, _) = settings();
        let ctx = &mut Ctx::empty();
        act(&mut s, ctx, Action::Down);
        assert!(matches!(act(&mut s, ctx, Action::Back), Transition::Pop));
    }

    #[test]
    fn a_section_without_rows_cant_be_entered() {
        let (mut s, _) = settings();
        let ctx = &mut Ctx::empty();
        act(&mut s, ctx, Action::Down);
        for action in [Action::Right, Action::Confirm] {
            act(&mut s, ctx, action);
            assert_eq!(at(&s), (Focus::Sections, "Empty", 0));
        }
        assert_eq!(s.hints(), [Hint::new(&[Action::Back], "Back")]);
        let mut real = Settings::new();
        for _ in 0..7 {
            act(&mut real, ctx, Action::Down);
        }
        act(&mut real, ctx, Action::Right);
        assert_eq!(at(&real), (Focus::Sections, "About", 0));
    }

    #[test]
    fn confirm_on_a_row_goes_to_its_section_and_so_does_input_the_section_takes() {
        let (mut s, log) = settings();
        let ctx = &mut Ctx::empty();
        act(&mut s, ctx, Action::Right);
        act(&mut s, ctx, Action::Down);
        act(&mut s, ctx, Action::Confirm);
        act(&mut s, ctx, Action::Right);
        assert_eq!(*log.borrow(), ["confirm 1", "right 1"]);
        assert_eq!(at(&s), (Focus::Rows, "A", 1));
    }

    #[test]
    fn the_hints_name_what_confirm_does_where_the_focus_is() {
        let (mut s, _) = settings();
        let ctx = &mut Ctx::empty();
        act(&mut s, ctx, Action::Up);
        let back = Hint::new(&[Action::Back], "Back");
        assert_eq!(s.hints(), [Hint::new(&[Action::Confirm], "Open"), back.clone()]);
        act(&mut s, ctx, Action::Right);
        assert_eq!(s.hints(), [Hint::new(&[Action::Confirm], "Do"), back]);
    }

    #[test]
    fn a_click_focuses_a_section_or_a_row_and_a_click_on_the_focused_row_acts() {
        let (mut s, log) = settings();
        let ctx = &mut Ctx::empty();
        act(&mut s, ctx, Action::Up);
        click(&mut s, ctx, section_rect(2));
        assert_eq!(at(&s), (Focus::Sections, "B", 0));
        click(&mut s, ctx, section_rect(2));
        assert_eq!(
            at(&s),
            (Focus::Rows, "B", 0),
            "a click on the focused section enters it"
        );
        click(&mut s, ctx, section_rect(0));
        assert_eq!(at(&s), (Focus::Sections, "A", 0));
        let rows = row_rects(&s.rows);
        click(&mut s, ctx, rows[2].0);
        assert_eq!(at(&s), (Focus::Rows, "A", 2));
        assert!(log.borrow().is_empty());
        click(&mut s, ctx, rows[2].0);
        assert_eq!(*log.borrow(), ["confirm 2"]);
    }

    /// A mouse moves onto a row before it clicks, which focuses the row: a click on a choice row's
    /// ‹ then steps it back and one on its › forward, at once, and one on its title acts on it as
    /// Confirm does, stepping it forward (FR-UI-1).
    #[test]
    fn a_click_on_a_choice_rows_arrows_steps_it_at_once() {
        let ctx = &mut Ctx::empty();
        let mut s = Settings::new();
        for _ in 0..6 {
            act(&mut s, ctx, Action::Down);
        }
        assert_eq!(at(&s), (Focus::Sections, "Display", 0));
        // As they are drawn, left and right of the value.
        s.arrows = (row_rects(&s.rows).into_iter())
            .flat_map(|(r, i)| {
                let arrow = |x| Rect::new(r.x + r.w - x, r.y, 44.0, r.h);
                [
                    (arrow(230.0), (i, Action::Left)),
                    (arrow(74.0), (i, Action::Right)),
                ]
            })
            .collect();
        // What a mouse sends: a move onto the spot, then the click there.
        let mouse = |s: &mut Settings, ctx: &mut Ctx, x: f32, y: f32| {
            s.handle(Input::Pointer(Pointer::Move { x, y }), ctx);
            s.handle(Input::Pointer(Pointer::Click { x, y }), ctx);
        };
        let arrow = |s: &Settings, row, action| {
            let &(r, _) = s.arrows.iter().find(|(_, hit)| *hit == (row, action)).unwrap();
            (r.x + r.w / 2.0, r.y + r.h / 2.0)
        };
        assert_eq!(ctx.games_per_row, 6);

        let (x, y) = arrow(&s, 2, Action::Left);
        mouse(&mut s, ctx, x, y);
        assert_eq!(ctx.games_per_row, 5, "‹ steps back once");
        assert_eq!(at(&s), (Focus::Rows, "Display", 2), "and focuses the row");

        act(&mut s, ctx, Action::Back);
        let (x, y) = arrow(&s, 2, Action::Right);
        mouse(&mut s, ctx, x, y);
        assert_eq!(ctx.games_per_row, 6, "› steps forward once");
        mouse(&mut s, ctx, x, y);
        assert_eq!(ctx.games_per_row, 7, "and again");

        act(&mut s, ctx, Action::Back);
        let title = row_rects(&s.rows)[2].0;
        mouse(&mut s, ctx, RX + 42.0, title.y + 10.0);
        assert_eq!(at(&s), (Focus::Rows, "Display", 2));
        assert_eq!(ctx.games_per_row, 8, "a click on the title steps it forward once");
    }

    /// The keyboard moves the focus away from the row under a pointer that stays still: a move
    /// event that didn't move the pointer leaves the focus where the keyboard put it.
    #[test]
    fn a_pointer_that_did_not_move_takes_no_focus_from_the_keyboard() {
        let (mut s, log) = settings();
        let ctx = &mut Ctx::empty();
        act(&mut s, ctx, Action::Up);
        let r = row_rects(&s.rows)[1].0;
        let over = |x: f32| Input::Pointer(Pointer::Move { x, y: r.y + 10.0 });
        s.handle(over(r.x + 10.0), ctx);
        assert_eq!(at(&s), (Focus::Rows, "A", 1));
        act(&mut s, ctx, Action::Down);
        assert_eq!(at(&s), (Focus::Rows, "A", 2));
        s.handle(over(r.x + 10.0), ctx);
        assert_eq!(
            at(&s),
            (Focus::Rows, "A", 2),
            "the pointer stayed: the keyboard's focus stays"
        );
        s.handle(over(r.x + 11.0), ctx);
        assert_eq!(at(&s), (Focus::Rows, "A", 1), "it moved: the row under it");
        assert!(log.borrow().is_empty(), "nothing acted");
    }

    #[test]
    fn the_pointer_over_a_row_focuses_it() {
        let (mut s, log) = settings();
        let ctx = &mut Ctx::empty();
        act(&mut s, ctx, Action::Up);
        let r = row_rects(&s.rows)[1].0;
        s.handle(
            Input::Pointer(Pointer::Move {
                x: r.x + 10.0,
                y: r.y + 10.0,
            }),
            ctx,
        );
        assert_eq!(at(&s), (Focus::Rows, "A", 1));
        s.handle(Input::Pointer(Pointer::Move { x: 5.0, y: 5.0 }), ctx);
        assert_eq!(at(&s), (Focus::Rows, "A", 1), "off the rows, the focus stays");
        assert!(log.borrow().is_empty(), "nothing acted");
    }

    #[test]
    fn a_danger_row_stands_apart_and_a_row_with_two_lines_under_its_name_is_taller() {
        let rows = [
            Row::new("a"),
            Row::new("b").sub("s").sub_lines(2),
            Row::new("c").danger(),
        ];
        let rects: Vec<_> = row_rects(&rows).into_iter().map(|(r, _)| (r.y, r.h)).collect();
        assert_eq!(rects, [(228.0, 84.0), (324.0, 112.0), (472.0, 84.0)]);
    }

    #[test]
    fn a_row_starting_a_group_leaves_room_for_its_heading() {
        let rows = [Row::new("a").sub("s"), Row::new("b").group("G"), Row::new("c")];
        let rects: Vec<_> = row_rects(&rows).into_iter().map(|(r, _)| r.y).collect();
        assert_eq!(rects, [228.0, 376.0, 472.0]);
    }

    /// Settings with one section of twenty rows, the focus in them.
    fn long(ctx: &mut Ctx) -> Settings {
        let log = Rc::default();
        let name = "Long";
        let mut s = Settings::with_sections(vec![Box::new(Fake { name, n: 20, log })]);
        act(&mut s, ctx, Action::Up);
        act(&mut s, ctx, Action::Right);
        s
    }

    #[test]
    fn the_focused_row_scrolls_into_view_and_a_taller_canvas_leaves_no_space_below() {
        let ctx = &mut Ctx::empty();
        let mut s = long(ctx);
        s.fit_scroll(ctx);
        assert_eq!(s.scroll.value(), 0.0);
        for _ in 0..19 {
            act(&mut s, ctx, Action::Down);
        }
        s.fit_scroll(ctx);
        let (last, i) = s.placed().pop().unwrap();
        assert_eq!((i, last.y + last.h, last.h), (19, desk::bottom(), ROW_H));
        crate::ui::with_h(1200.0, || {
            s.fit_scroll(ctx);
            let (last, _) = s.placed().pop().unwrap();
            assert_eq!(last.y + last.h, desk::bottom());
        });
    }

    #[test]
    fn the_wheel_scrolls_the_rows_and_a_click_lands_on_the_row_that_shows_there() {
        let ctx = &mut Ctx::empty();
        let mut s = long(ctx);
        s.fit_scroll(ctx);
        s.handle(Input::Pointer(Pointer::Wheel { dy: -2.0 }), ctx);
        s.fit_scroll(ctx);
        assert_eq!(at(&s), (Focus::Rows, "Long", 0), "the focus stays");
        click(&mut s, ctx, Rect::new(RX, TOP, RW, ROW_H));
        assert_eq!(s.row(), 2, "two rows further down");
        s.handle(Input::Pointer(Pointer::Wheel { dy: 9.0 }), ctx);
        s.fit_scroll(ctx);
        assert_eq!(s.scroll.value(), 0.0, "no further than the first row");
    }
}
