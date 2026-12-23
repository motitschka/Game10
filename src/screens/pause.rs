//! The Pause Menu over a running Game (FR-EMB-3, FR-EMB-4, FR-EMB-5), after `screen_pause` in
//! `design/generate_mockups.py`. It only decides what the player asked for; the session beneath
//! it carries out saving, loading and quitting (see `session::sdl`).

use crate::ctx::Ctx;
use crate::session::states::{Rgb, SLOTS};
use crate::speedrun::Comparison;
use crate::speedrun::live::Control;
use crate::ui::anim::{Eased, FADE_TAU, FOCUS_TAU};
use crate::ui::cover::{ellipsize, fit_lines, focus_ring};
use crate::ui::gfx::{Align, Gfx, Layer, TextStyle};
use crate::ui::input::{Action, Input, Pointer};
use crate::ui::nav::{Hint, Screen, Transition};
use crate::ui::text::Weight;
use crate::ui::theme::{ACCENT, Colour, DANGER, DIM, LINE, MUTED, SURFACE, SURFACE2, TEXT, WARN};
use crate::ui::{self, M, Rect, W, hit};

/// What the player asked the session to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    /// Save to slot 1 to 3.
    Save(usize),
    Load(usize),
    /// Resets the Core, as if the power button were pressed: the Resume State never freezes the
    /// bad moment (FR-EMB-4).
    Restart,
    Quit,
    /// Undo split, Skip split or Reset, for the Run's timer.
    Control(Control),
    /// Shows or hides the splits panel.
    ShowPanel(bool),
    CompareWith(Comparison),
}

/// The controls with an item during a Run, in the order of [`RunInfo::controls`].
pub const RUN_CONTROLS: [Control; 3] = [Control::Undo, Control::Skip, Control::Reset];

/// What the menu shows of the Run it is over (FR-RUN-11), kept up to date by the session.
#[derive(Debug, Clone, PartialEq)]
pub struct RunInfo {
    /// "<System> · <Category> · Attempt <n>".
    pub meta: String,
    /// For each of [`RUN_CONTROLS`], whether it would do anything now, and its key.
    pub controls: [(bool, String); RUN_CONTROLS.len()],
    pub panel_shown: bool,
    pub comparison: Comparison,
    /// Where the splits panel is, if it shows, in logical pixels: the menu doesn't dim it.
    pub panel: Option<Rect>,
}

impl RunInfo {
    /// Whether a Run is on the timer, so there is one to reset.
    fn going(&self) -> bool {
        self.controls[2].0
    }
}

/// A full slot: when it was saved and its screenshot, if that could be read.
#[derive(Debug, Clone, PartialEq)]
pub struct SlotInfo {
    pub when: String,
    pub thumb: Option<Rgb>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    List,
    Save,
    Load,
    /// Asking "Restart the Game?" over the list, drawn like `screens::confirm::Confirm`.
    ConfirmRestart,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Item {
    Resume,
    Save,
    Load,
    Restart,
    Quit,
    /// One of [`RUN_CONTROLS`], by its place there.
    Control(usize),
    RestartRun,
    /// Hides or shows the splits panel.
    Timer,
    /// Switches the comparison, also with Left and Right.
    Compare,
}

const ITEMS: [Item; 5] = [Item::Resume, Item::Save, Item::Load, Item::Restart, Item::Quit];
/// The items during a Run (FR-RUN-11).
const RUN_ITEMS: [Item; 10] = [
    Item::Resume,
    Item::Control(0),
    Item::Control(1),
    Item::Control(2),
    Item::RestartRun,
    Item::Timer,
    Item::Compare,
    Item::Save,
    Item::Load,
    Item::Quit,
];
/// Which of [`RUN_ITEMS`] start a new group, with a rule above.
const RUN_GROUPS: [usize; 2] = [1, 7];
const RESTART_TITLE: &str = "Restart the Game?";
const RESTART_BODY: &str = "Progress since your last save is lost. Your In-game Save and Save States stay.";
const CONFIRM_PAD: f32 = 56.0;
const CONFIRM_TITLE_H: f32 = 42.0;
const CONFIRM_BUTTON_W: f32 = 200.0;
const CONFIRM_BUTTON_H: f32 = 64.0;
const CONFIRM_BUTTON_GAP: f32 = 16.0;
const CONFIRM_PANEL_W: f32 = 960.0;
const THUMB_KEYS: [&str; SLOTS] = ["pause-slot-1", "pause-slot-2", "pause-slot-3"];
const CARD_W: f32 = 360.0;
const CARD_H: f32 = 270.0;
const CARD_X: f32 = 680.0;
const CARD_Y: f32 = 366.0;
const CARD_PITCH: f32 = 392.0;
/// How dark the frozen Game is behind the menu: darker than the mockup's `dim(sv, 0.6)`, so the
/// slot labels stay legible over a bright Game.
const BACKDROP: f32 = 0.72;

struct Slot {
    /// `None` when empty.
    when: Option<String>,
    has_thumb: bool,
    error: Option<&'static str>,
}

pub struct PauseMenu {
    /// Which of the [items](PauseMenu::items) can be chosen: a Core without states has no Save state or Load state,
    /// and one that can't restart has no Restart game (see [`PauseMenu::with_capabilities`]).
    available: Vec<bool>,
    /// Why some items can't be chosen, shown under the list.
    unavailable_note: Option<&'static str>,
    /// Whether the Core has Save States, and whether it can restart.
    capabilities: (bool, bool),
    /// The Run the menu is over, if it is one.
    run: Option<RunInfo>,
    /// How far the menu has come in, 0 to 1: it slides and fades in over the dimmed Game.
    appear: Eased,
    /// Where the list's highlight bar is drawn, eased between rows.
    bar: Eased,
    title: String,
    /// "<System> · <Playtime> played".
    meta: String,
    view: View,
    item: usize,
    /// The focused slot in a slot view; `None` in the load view when every slot is empty.
    slot: Option<usize>,
    slots: Vec<Slot>,
    /// Screenshots to hand to `Gfx` on the next draw: `None` forgets a slot's old one.
    uploads: Vec<(usize, Option<Rgb>)>,
    request: Option<Request>,
    item_hits: Vec<(Rect, usize)>,
    slot_hits: Vec<(Rect, usize)>,
    /// In `View::ConfirmRestart`: whether "Restart" has the focus rather than Cancel.
    restart_focused: bool,
    confirm_hits: Vec<(Rect, bool)>,
}

impl PauseMenu {
    pub fn new(title: &str, meta: String, slots: Vec<Option<SlotInfo>>) -> PauseMenu {
        let mut menu = PauseMenu {
            available: vec![true; ITEMS.len()],
            unavailable_note: None,
            capabilities: (true, true),
            run: None,
            appear: Eased::new(0.0),
            bar: Eased::new(LIST_Y),
            title: title.to_owned(),
            meta,
            view: View::List,
            item: 0,
            slot: None,
            slots: Vec::new(),
            uploads: Vec::new(),
            request: None,
            item_hits: Vec::new(),
            slot_hits: Vec::new(),
            restart_focused: false,
            confirm_hits: Vec::new(),
        };
        for (i, info) in slots.into_iter().enumerate() {
            menu.slots.push(Slot {
                when: None,
                has_thumb: false,
                error: None,
            });
            menu.set_slot(i, info);
        }
        menu
    }

    /// The same menu for a Core that may lack Save States (`states`) or Restart (`resets`): those
    /// items show greyed out, with a note why, and focus skips them.
    pub fn with_capabilities(mut self, states: bool, resets: bool) -> PauseMenu {
        self.capabilities = (states, resets);
        self.refresh();
        self.unavailable_note = match (states, resets) {
            (true, true) => None,
            (false, false) => Some("This System's Core can't save states or restart a game."),
            (false, true) => Some("This System's Core can't save states."),
            (true, false) => Some("This System's Core can't restart a game."),
        };
        self
    }

    /// The same menu over a Run, which has more items.
    pub fn with_run(mut self, run: RunInfo) -> PauseMenu {
        self.set_run(run);
        self.bar.jump(self.row(self.item).y);
        self
    }

    /// The Run went on, or something was done to it. The focus stays, even on an item that can't be
    /// chosen any more, so a second press of Confirm never lands on another one.
    pub fn set_run(&mut self, run: RunInfo) {
        self.run = Some(run);
        self.refresh();
    }

    fn items(&self) -> &'static [Item] {
        if self.run.is_some() { &RUN_ITEMS } else { &ITEMS }
    }

    /// Works out which items can be chosen.
    fn refresh(&mut self) {
        let (states, resets) = self.capabilities;
        let can = |item: &Item| match *item {
            Item::Save | Item::Load => states,
            Item::Restart | Item::RestartRun => resets,
            Item::Control(i) => self.run.as_ref().is_some_and(|run| run.controls[i].0),
            Item::Resume | Item::Timer | Item::Compare | Item::Quit => true,
        };
        self.available = self.items().iter().map(can).collect();
    }

    fn label(&self, item: Item) -> &'static str {
        match item {
            Item::Resume => "Resume",
            Item::Save => "Save state",
            Item::Load => "Load state",
            Item::Restart => "Restart game",
            Item::Quit => "Quit to library",
            Item::Control(i) => match RUN_CONTROLS[i] {
                Control::Split => "Split",
                Control::Undo => "Undo split",
                Control::Skip => "Skip split",
                Control::Reset => "Reset",
            },
            Item::RestartRun => "Restart run",
            Item::Timer if self.run.as_ref().is_some_and(|run| !run.panel_shown) => "Show timer",
            Item::Timer => "Hide timer",
            Item::Compare => "Compare against",
        }
    }

    /// Where item `i`'s row is.
    fn row(&self, i: usize) -> Rect {
        let (y, h) = if self.run.is_some() {
            let groups = RUN_GROUPS.iter().filter(|&&first| first <= i).count();
            let y = RUN_LIST_Y + i as f32 * RUN_LIST_PITCH + groups as f32 * RUN_GROUP_GAP;
            (y, 56.0)
        } else {
            (LIST_Y + i as f32 * LIST_PITCH, 70.0)
        };
        Rect::new(M - 24.0, y, 456.0, h)
    }

    /// Asks for the other comparison.
    fn switch_comparison(&mut self) {
        let other = self.run.as_ref().map(|run| run.comparison.other());
        self.request = other.map(Request::CompareWith);
    }

    /// The available item after `from` in direction `step` (±1), or `from` when there is none.
    fn next_available(&self, from: usize, step: isize) -> usize {
        let mut i = from as isize + step;
        while (0..self.available.len() as isize).contains(&i) {
            if self.available[i as usize] {
                return i as usize;
            }
            i += step;
        }
        from
    }

    fn set_slot(&mut self, i: usize, info: Option<SlotInfo>) {
        let (when, thumb) = info.map_or((None, None), |s| (Some(s.when), s.thumb));
        self.slots[i] = Slot {
            when,
            has_thumb: thumb.is_some(),
            error: None,
        };
        self.uploads.push((i, thumb));
    }

    pub fn view(&self) -> View {
        self.view
    }

    pub fn focused_slot(&self) -> Option<usize> {
        self.slot
    }

    /// Asks for `request`, as choosing it in the menu does.
    #[cfg(test)]
    pub fn ask(&mut self, request: Request) {
        self.request = Some(request);
    }

    /// The request the player made, for the session to carry out.
    pub fn take_request(&mut self) -> Option<Request> {
        self.request.take()
    }

    /// Slot `n` (1 to 3) was saved: show its new screenshot and time, or why it failed.
    pub fn saved(&mut self, n: usize, info: Result<SlotInfo, ()>) {
        match info {
            Ok(info) => self.set_slot(n - 1, Some(info)),
            Err(()) => self.slots[n - 1].error = Some("Couldn't save to this slot"),
        }
    }

    /// Slot `n` (1 to 3) couldn't be loaded.
    pub fn load_failed(&mut self, n: usize) {
        self.slots[n - 1].error = Some("Couldn't load this state");
    }

    fn selectable(&self, i: usize) -> bool {
        self.view == View::Save || self.slots[i].when.is_some()
    }

    fn open(&mut self, item: usize) -> Transition {
        if !self.available[item] {
            return Transition::None;
        }
        self.item = item;
        match self.items()[item] {
            Item::Resume => return Transition::Pop,
            Item::Save => {
                self.view = View::Save;
                self.slot = Some(0);
            }
            Item::Load => {
                self.view = View::Load;
                self.slot = (0..SLOTS).find(|&i| self.selectable(i));
            }
            Item::Restart => {
                self.view = View::ConfirmRestart;
                self.restart_focused = false;
            }
            // Without asking: a runner restarts often, and the Run so far is recorded.
            Item::RestartRun => self.request = Some(Request::Restart),
            Item::Control(i) => self.request = Some(Request::Control(RUN_CONTROLS[i])),
            Item::Timer => {
                let shown = self.run.as_ref().is_some_and(|run| run.panel_shown);
                self.request = Some(Request::ShowPanel(!shown));
            }
            Item::Compare => self.switch_comparison(),
            Item::Quit => self.request = Some(Request::Quit),
        }
        Transition::None
    }

    fn back_to_list(&mut self) {
        self.view = View::List;
        self.slot = None;
        for slot in &mut self.slots {
            slot.error = None;
        }
    }

    /// Closes the restart confirmation, asking the session to restart first if `yes`.
    fn choose_restart(&mut self, yes: bool) {
        if yes {
            self.request = Some(Request::Restart);
        }
        self.back_to_list();
    }

    fn activate_slot(&mut self, i: usize) {
        if !self.selectable(i) {
            return;
        }
        self.slot = Some(i);
        self.request = Some(match self.view {
            View::Load => Request::Load(i + 1),
            _ => Request::Save(i + 1),
        });
    }

    /// Moves slot focus one step `dir` (-1 or 1), skipping slots that can't be chosen.
    fn move_slot(&mut self, dir: isize) {
        let Some(from) = self.slot else { return };
        let mut i = from as isize + dir;
        while (0..SLOTS as isize).contains(&i) {
            if self.selectable(i as usize) {
                self.slot = Some(i as usize);
                return;
            }
            i += dir;
        }
    }

    /// The "Restart the Game?" dialog, over the Pause Menu's list, laid out like
    /// `screens::confirm::Confirm`.
    fn draw_restart_confirm(&mut self, gfx: &mut Gfx<'_>) {
        gfx.fill_window(Colour::hex(0x000000).alpha(0.62));
        let title_style = TextStyle::new(34, Weight::Bold, TEXT);
        let body_style = TextStyle::new(22, Weight::Regular, MUTED);
        let lines = gfx.wrap(RESTART_TITLE, title_style, CONFIRM_PANEL_W - 2.0 * CONFIRM_PAD);
        let h = CONFIRM_PAD
            + lines.len() as f32 * CONFIRM_TITLE_H
            + 24.0
            + 34.0
            + 48.0
            + CONFIRM_BUTTON_H
            + CONFIRM_PAD;
        let p = Rect::new(
            (W - CONFIRM_PANEL_W) / 2.0,
            (ui::h() - h) / 2.0,
            CONFIRM_PANEL_W,
            h,
        );
        gfx.fill_round_rect(p, 20.0, SURFACE);
        gfx.stroke_round_rect(p, 20.0, 1.0, LINE);
        let x = p.x + CONFIRM_PAD;
        let mut y = p.y + CONFIRM_PAD - 8.0;
        for line in &lines {
            y += CONFIRM_TITLE_H;
            gfx.text(x, y, line, title_style, Align::Left);
        }
        gfx.text(x, y + 24.0 + 34.0, RESTART_BODY, body_style, Align::Left);
        self.confirm_hits.clear();
        let top = p.y + p.h - CONFIRM_PAD - CONFIRM_BUTTON_H;
        let mut right = p.x + p.w - CONFIRM_PAD;
        for (yes, label) in [(true, "Restart"), (false, "Cancel")] {
            let r = Rect::new(right - CONFIRM_BUTTON_W, top, CONFIRM_BUTTON_W, CONFIRM_BUTTON_H);
            if yes == self.restart_focused {
                focus_ring(gfx, r, 14.0);
            }
            gfx.fill_round_rect(r, 14.0, SURFACE2);
            let ink = if yes { DANGER } else { TEXT };
            let style = TextStyle::new(22, Weight::Bold, ink);
            gfx.text(
                r.x + r.w / 2.0,
                r.y + r.h / 2.0 + 8.0,
                label,
                style,
                Align::Centre,
            );
            self.confirm_hits.push((r, yes));
            right -= CONFIRM_BUTTON_W + CONFIRM_BUTTON_GAP;
        }
    }
}

impl Screen for PauseMenu {
    fn title(&self) -> &str {
        &self.title
    }

    fn is_modal(&self) -> bool {
        true
    }

    fn handle(&mut self, input: Input, _: &mut Ctx) -> Transition {
        if self.view == View::ConfirmRestart {
            match input {
                Input::Action(Action::Left) => self.restart_focused = false,
                Input::Action(Action::Right) => self.restart_focused = true,
                Input::Action(Action::Confirm) => self.choose_restart(self.restart_focused),
                Input::Action(Action::Back) | Input::Pointer(Pointer::Back) => self.back_to_list(),
                Input::Pointer(Pointer::Click { x, y }) => {
                    if let Some(yes) = hit(&self.confirm_hits, x, y) {
                        self.choose_restart(yes);
                    }
                }
                _ => {}
            }
            return Transition::None;
        }
        let list = self.view == View::List;
        match input {
            Input::Action(Action::Up) if list => self.item = self.next_available(self.item, -1),
            Input::Action(Action::Down) if list => self.item = self.next_available(self.item, 1),
            Input::Action(Action::Confirm) if list => return self.open(self.item),
            Input::Action(Action::Back) | Input::Pointer(Pointer::Back) if list => return Transition::Pop,
            Input::Action(Action::Left | Action::Right)
                if list && self.items()[self.item] == Item::Compare =>
            {
                self.switch_comparison();
            }
            Input::Action(Action::Left) if !list => self.move_slot(-1),
            Input::Action(Action::Right) if !list => self.move_slot(1),
            Input::Action(Action::Confirm) => {
                if let Some(i) = self.slot {
                    self.activate_slot(i);
                }
            }
            Input::Action(Action::Back) | Input::Pointer(Pointer::Back) => self.back_to_list(),
            Input::Pointer(Pointer::Move { x, y }) => {
                if let Some(i) = hit(&self.item_hits, x, y).filter(|&i| list && self.available[i]) {
                    self.item = i;
                } else if let Some(i) = hit(&self.slot_hits, x, y).filter(|&i| !list && self.selectable(i)) {
                    self.slot = Some(i);
                }
            }
            Input::Pointer(Pointer::Click { x, y }) => {
                if let Some(i) = hit(&self.item_hits, x, y) {
                    self.back_to_list();
                    return self.open(i);
                } else if let Some(i) = hit(&self.slot_hits, x, y).filter(|_| !list) {
                    self.activate_slot(i);
                }
            }
            _ => {}
        }
        Transition::None
    }

    fn draw(&mut self, gfx: &mut Gfx<'_>, ctx: &Ctx) {
        for (i, thumb) in self.uploads.drain(..) {
            gfx.set_image(THUMB_KEYS[i], thumb.as_ref());
        }
        self.appear.set(1.0);
        let t = self.appear.step(ctx.animate, FADE_TAU);
        // The whole window: the Game's picture can reach past the canvas, as on a window wider
        // than 16:9 (ADR 0020).
        let backdrop = Colour::hex(0x000000).alpha(BACKDROP * t);
        // The slots are drawn where the splits panel is, so only the list leaves that bright.
        let bright = self.run.as_ref().and_then(|run| run.panel);
        match bright.filter(|_| self.view == View::List) {
            Some(panel) => gfx.fill_window_around(panel, backdrop),
            None => gfx.fill_window(backdrop),
        }
        let layer = Layer {
            dx: -(1.0 - t) * SLIDE_IN,
            dy: 0.0,
            opacity: t,
        };
        self.bar.set(self.row(self.item).y);
        self.bar.step(ctx.animate, FOCUS_TAU);
        gfx.with_layer(layer, |gfx| self.draw_panel(gfx));
    }
    fn hints(&self) -> Vec<Hint> {
        let (confirm, back) = match self.view {
            View::List => ("Select", "Resume"),
            View::Save => ("Save here", "Back"),
            View::Load => ("Load", "Back"),
            View::ConfirmRestart => ("Choose", "Cancel"),
        };
        let mut hints = vec![
            Hint::new(&[Action::Confirm], confirm),
            Hint::new(&[Action::Back], back),
        ];
        if self.view == View::List && self.items()[self.item] == Item::Compare {
            hints.insert(0, Hint::new(&[Action::Left, Action::Right], "Compare against"));
        }
        hints
    }

    fn pause_menu(&mut self) -> Option<&mut PauseMenu> {
        Some(self)
    }
}

/// How far the panel slides in from, in logical pixels.
const SLIDE_IN: f32 = 72.0;
/// Where the list's first row is, and the distance between rows.
const LIST_Y: f32 = 320.0;
const LIST_PITCH: f32 = 84.0;
/// The same during a Run, whose list is longer, and the extra distance between its groups.
const RUN_LIST_Y: f32 = 272.0;
const RUN_LIST_PITCH: f32 = 60.0;
const RUN_GROUP_GAP: f32 = 18.0;
/// How much higher the heading is during a Run.
const RUN_HEADING_UP: f32 = 22.0;
/// How far above the bottom the "Opens with…" footer's baseline is: at 960 on a 1080 canvas.
const FOOTER_FROM_BOTTOM: f32 = 120.0;

impl PauseMenu {
    /// Everything but the dimmed Game behind: the panel, full height (`ui::h`), and what the
    /// current view shows. The list and the slots hang from the top, the footer keeps its distance
    /// from the bottom and the restart dialog stays centred (ADR 0018).
    fn draw_panel(&mut self, gfx: &mut Gfx<'_>) {
        gfx.fill_rect(Rect::new(0.0, 0.0, 600.0, ui::h()), SURFACE.alpha(0.94));
        gfx.fill_rect(Rect::new(600.0, 0.0, 1.0, ui::h()), LINE);
        let up = if self.run.is_some() { RUN_HEADING_UP } else { 0.0 };
        let mut x = M;
        for c in "PAUSED".chars() {
            let style = TextStyle::new(15, Weight::Bold, ACCENT);
            x += gfx.text(x, 170.0 - up, &c.to_string(), style, Align::Left) + 3.0;
        }
        let big = TextStyle::new(40, Weight::ExtraBold, TEXT);
        let title = fit_lines(&self.title, 600.0 - 2.0 * M + 48.0, 1, |s| gfx.measure(s, big));
        gfx.text(M, 228.0 - up, title.first().map_or("", |s| s), big, Align::Left);
        let meta = TextStyle::new(19, Weight::Medium, MUTED);
        let line = match &self.run {
            Some(run) => &ellipsize(&run.meta, 600.0 - M - 24.0, |s| gfx.measure(s, meta)),
            None => &self.meta,
        };
        gfx.text(M, 266.0 - up, line, meta, Align::Left);
        self.item_hits.clear();
        // The highlight glides between rows rather than jumping.
        let bar_y = self.bar.value();
        let bar = self.row(self.item);
        gfx.fill_round_rect(Rect { y: bar_y, ..bar }, 14.0, SURFACE2);
        let mark = if self.run.is_some() { 36.0 } else { 40.0 };
        let mark_y = bar_y + (bar.h - mark) / 2.0;
        gfx.fill_round_rect(Rect::new(bar.x, mark_y, 5.0, mark), 2.0, ACCENT);
        for (i, &item) in self.items().iter().enumerate() {
            let r = self.row(i);
            let base = r.y + r.h / 2.0 + 9.0;
            if self.run.is_some() && RUN_GROUPS.contains(&i) {
                gfx.fill_rect(Rect::new(M, r.y - 10.0, 408.0, 1.0), LINE);
            }
            let weight = if i == self.item {
                Weight::Bold
            } else {
                Weight::Medium
            };
            let ink = if self.available[i] { TEXT } else { DIM };
            let style = TextStyle::new(24, weight, ink);
            gfx.text(M, base, self.label(item), style, Align::Left);
            if self.available[i] && matches!(item, Item::Save | Item::Load | Item::Restart) {
                let arrow = TextStyle::new(26, Weight::SemiBold, MUTED);
                gfx.text(M + 408.0, base, "›", arrow, Align::Right);
            }
            if let Some(run) = &self.run {
                let extra = match item {
                    Item::Control(i) => run.controls[i].1.clone(),
                    Item::Load | Item::Quit if run.going() => "Resets the Run".to_owned(),
                    Item::Compare => format!("‹  {}  ›", run.comparison.label()),
                    _ => String::new(),
                };
                let right = M + if item == Item::Load { 380.0 } else { 408.0 };
                let ink = if item == Item::Compare { MUTED } else { DIM };
                let style = TextStyle::new(16, Weight::Medium, ink);
                gfx.text(right, base - 1.0, &extra, style, Align::Right);
            }
            self.item_hits.push((r, i));
        }
        let footer_y = ui::h() - FOOTER_FROM_BOTTOM;
        if self.run.is_some() {
            // The list reaches down to here, so the note takes the line's place.
            let line = self
                .unavailable_note
                .unwrap_or("The timer keeps running while paused.");
            let style = TextStyle::new(16, Weight::Medium, MUTED);
            gfx.text(M, footer_y - 28.0, line, style, Align::Left);
        } else if let Some(note) = self.unavailable_note {
            let style = TextStyle::new(17, Weight::Medium, MUTED);
            let y = LIST_Y + ITEMS.len() as f32 * LIST_PITCH + 24.0;
            for (k, line) in gfx.wrap(note, style, 600.0 - 2.0 * M).iter().enumerate() {
                gfx.text(M, y + k as f32 * 24.0, line, style, Align::Left);
            }
        }
        let footer = TextStyle::new(16, Weight::Medium, DIM);
        let opens = "Opens with Guide, Select + Start, or Esc";
        gfx.text(M, footer_y, opens, footer, Align::Left);
        self.slot_hits.clear();
        if self.view == View::List {
            return;
        }
        if self.view == View::ConfirmRestart {
            self.draw_restart_confirm(gfx);
            return;
        }
        let heading = if self.view == View::Save {
            "Save to slot"
        } else {
            "Load from slot"
        };
        let heading_style = TextStyle::new(30, Weight::ExtraBold, TEXT);
        gfx.text(CARD_X, 330.0, heading, heading_style, Align::Left);
        for (i, key) in THUMB_KEYS.into_iter().enumerate() {
            let r = Rect::new(CARD_X + i as f32 * CARD_PITCH, CARD_Y, CARD_W, CARD_H);
            let fade = if self.selectable(i) { 1.0 } else { 0.4 };
            let slot = &self.slots[i];
            if self.slot == Some(i) {
                gfx.stroke_round_rect(r.inset(-6.0), 16.0, 4.0, TEXT);
            }
            if slot.when.is_some() && slot.has_thumb && gfx.draw_image(key, r) {
                gfx.stroke_round_rect(r, 12.0, 2.0, LINE);
            } else {
                gfx.fill_round_rect(r, 12.0, SURFACE.alpha(fade));
                gfx.stroke_round_rect_dashed(r, 12.0, 2.0, 10.0, 8.0, LINE.alpha(fade));
                if slot.when.is_none() {
                    let style = TextStyle::new(22, Weight::SemiBold, MUTED.alpha(fade));
                    gfx.text(
                        r.x + CARD_W / 2.0,
                        r.y + 146.0,
                        "+  Empty slot",
                        style,
                        Align::Centre,
                    );
                }
            }
            let name = TextStyle::new(22, Weight::Bold, TEXT.alpha(fade));
            gfx.text(r.x, r.y + 312.0, &format!("Slot {}", i + 1), name, Align::Left);
            let (line, colour) = match (slot.error, &slot.when) {
                (Some(error), _) => (error, WARN),
                (None, Some(when)) => (when.as_str(), MUTED),
                (None, None) => ("Empty", MUTED.alpha(fade)),
            };
            let style = TextStyle::new(18, Weight::Medium, colour);
            gfx.text(r.x, r.y + 340.0, line, style, Align::Left);
            self.slot_hits.push((r, i));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn act(menu: &mut PauseMenu, action: Action) -> Transition {
        menu.handle(Input::Action(action), &mut Ctx::empty())
    }

    fn full(when: &str) -> Option<SlotInfo> {
        Some(SlotInfo {
            when: when.to_owned(),
            thumb: None,
        })
    }

    #[test]
    fn save_state_opens_the_save_view_and_back_returns_to_the_list() {
        let mut menu = PauseMenu::new(
            "Chrono Trigger",
            "SNES · 0h 01m played".into(),
            vec![None, None, None],
        );
        assert!(matches!(act(&mut menu, Action::Down), Transition::None));
        act(&mut menu, Action::Confirm);
        assert_eq!((menu.view(), menu.focused_slot()), (View::Save, Some(0)));
        act(&mut menu, Action::Right);
        act(&mut menu, Action::Right);
        act(&mut menu, Action::Right);
        assert_eq!(
            menu.focused_slot(),
            Some(2),
            "empty slots can be saved to; focus stops at the end"
        );
        act(&mut menu, Action::Confirm);
        assert_eq!(menu.take_request(), Some(Request::Save(3)));
        assert_eq!(menu.take_request(), None);
        menu.saved(3, Ok(full("Today, 21:14").unwrap()));
        assert_eq!(menu.view(), View::Save, "stays in the save view");
        assert!(matches!(act(&mut menu, Action::Back), Transition::None));
        assert_eq!(menu.view(), View::List);
        assert!(
            matches!(act(&mut menu, Action::Back), Transition::Pop),
            "Back resumes"
        );
    }

    #[test]
    fn the_load_view_skips_empty_slots() {
        let mut menu = PauseMenu::new("T", String::new(), vec![None, full("a"), None]);
        act(&mut menu, Action::Down);
        act(&mut menu, Action::Down);
        act(&mut menu, Action::Confirm);
        assert_eq!((menu.view(), menu.focused_slot()), (View::Load, Some(1)));
        act(&mut menu, Action::Left);
        act(&mut menu, Action::Right);
        assert_eq!(menu.focused_slot(), Some(1));
        act(&mut menu, Action::Confirm);
        assert_eq!(menu.take_request(), Some(Request::Load(2)));

        let mut empty = PauseMenu::new("T", String::new(), vec![None, None, None]);
        empty.open(2);
        assert_eq!(empty.focused_slot(), None);
        act(&mut empty, Action::Confirm);
        assert_eq!(empty.take_request(), None, "nothing to load");
    }

    #[test]
    fn resume_pops_and_quit_asks_the_session() {
        let mut menu = PauseMenu::new("T", String::new(), vec![None, None, None]);
        assert!(matches!(act(&mut menu, Action::Confirm), Transition::Pop));
        for _ in 0..5 {
            act(&mut menu, Action::Down);
        }
        act(&mut menu, Action::Confirm);
        assert_eq!(menu.take_request(), Some(Request::Quit));
    }

    #[test]
    fn the_item_order_is_resume_save_load_restart_quit() {
        let menu = PauseMenu::new("T", String::new(), vec![None, None, None]);
        let labels: Vec<_> = menu.items().iter().map(|&item| menu.label(item)).collect();
        assert_eq!(
            labels,
            [
                "Resume",
                "Save state",
                "Load state",
                "Restart game",
                "Quit to library"
            ]
        );
    }

    #[test]
    fn restarting_asks_first_and_only_confirming_yields_a_request() {
        let mut menu = PauseMenu::new("T", String::new(), vec![None, None, None]);
        act(&mut menu, Action::Down);
        act(&mut menu, Action::Down);
        act(&mut menu, Action::Down);
        act(&mut menu, Action::Confirm);
        assert_eq!(menu.view(), View::ConfirmRestart, "asks before restarting");
        assert_eq!(menu.take_request(), None, "nothing happens until confirmed");

        // Cancel is focused first; confirming without moving focus does nothing.
        act(&mut menu, Action::Confirm);
        assert_eq!(menu.take_request(), None, "Cancel does nothing");
        assert_eq!(menu.view(), View::List, "back to the list either way");

        menu.open(3);
        act(&mut menu, Action::Right);
        act(&mut menu, Action::Confirm);
        assert_eq!(menu.take_request(), Some(Request::Restart));
        assert_eq!(menu.view(), View::List);
    }

    #[test]
    fn back_from_the_restart_confirm_yields_no_request() {
        let mut menu = PauseMenu::new("T", String::new(), vec![None, None, None]);
        menu.open(3);
        assert_eq!(menu.view(), View::ConfirmRestart);
        act(&mut menu, Action::Right);
        act(&mut menu, Action::Back);
        assert_eq!(menu.take_request(), None);
        assert_eq!(menu.view(), View::List, "Back returns to the list, not a request");
    }
    #[test]
    fn a_core_without_states_or_restart_greys_those_items_and_focus_skips_them() {
        let mut menu =
            PauseMenu::new("T", String::new(), vec![None, None, None]).with_capabilities(false, false);
        assert_eq!(menu.item, 0, "Resume");
        act(&mut menu, Action::Down);
        assert_eq!(menu.item, 4, "Down goes straight to Quit to library");
        act(&mut menu, Action::Up);
        assert_eq!(menu.item, 0, "and Up back to Resume");
        for item in 1..=3 {
            assert!(matches!(menu.open(item), Transition::None), "item {item}");
            assert_eq!(menu.view(), View::List, "item {item} doesn't open");
        }
        assert!(menu.unavailable_note.is_some());
    }

    #[test]
    fn a_core_without_states_but_with_restart_keeps_restart() {
        let mut menu =
            PauseMenu::new("T", String::new(), vec![None, None, None]).with_capabilities(false, true);
        act(&mut menu, Action::Down);
        assert_eq!(menu.item, 3, "Restart game");
        act(&mut menu, Action::Confirm);
        assert_eq!(menu.view(), View::ConfirmRestart);
    }

    #[test]
    fn every_item_is_available_by_default() {
        let menu = PauseMenu::new("T", String::new(), vec![None, None, None]);
        assert_eq!(menu.available, [true; 5]);
        assert_eq!(menu.unavailable_note, None);
    }

    fn run_info(can: [bool; 3]) -> RunInfo {
        let keys = ["Numpad 8", "Numpad 2", "Numpad 3"];
        RunInfo {
            meta: "SNES · 11 Exit · Attempt 144".into(),
            controls: std::array::from_fn(|i| (can[i], keys[i].to_owned())),
            panel_shown: true,
            comparison: Comparison::PersonalBest,
            panel: Some(Rect::new(1440.0, 0.0, 480.0, 1080.0)),
        }
    }

    fn over_a_run(can: [bool; 3]) -> PauseMenu {
        PauseMenu::new("T", String::new(), vec![None, None, None]).with_run(run_info(can))
    }

    /// FR-RUN-11, in the order of the mockup.
    #[test]
    fn a_runs_items_ask_for_what_they_say() {
        let mut menu = over_a_run([true; 3]);
        let labels: Vec<_> = menu.items().iter().map(|&item| menu.label(item)).collect();
        assert_eq!(
            labels,
            [
                "Resume",
                "Undo split",
                "Skip split",
                "Reset",
                "Restart run",
                "Hide timer",
                "Compare against",
                "Save state",
                "Load state",
                "Quit to library"
            ]
        );
        for expected in [
            Request::Control(Control::Undo),
            Request::Control(Control::Skip),
            Request::Control(Control::Reset),
            Request::Restart,
            Request::ShowPanel(false),
        ] {
            act(&mut menu, Action::Down);
            assert!(matches!(act(&mut menu, Action::Confirm), Transition::None));
            assert_eq!(menu.take_request(), Some(expected));
            assert_eq!(menu.view(), View::List, "nothing asks first");
        }
        let hidden = RunInfo {
            panel_shown: false,
            ..run_info([true; 3])
        };
        menu.set_run(hidden);
        assert_eq!(menu.label(Item::Timer), "Show timer");
        act(&mut menu, Action::Confirm);
        assert_eq!(menu.take_request(), Some(Request::ShowPanel(true)));
    }

    #[test]
    fn a_control_that_would_do_nothing_is_greyed_and_keeps_the_focus_it_had() {
        let mut menu = over_a_run([true, false, true]);
        act(&mut menu, Action::Down);
        act(&mut menu, Action::Down);
        assert_eq!(menu.label(menu.items()[menu.item]), "Reset", "past Skip split");
        act(&mut menu, Action::Up);
        menu.set_run(run_info([false, true, true]));
        act(&mut menu, Action::Confirm);
        assert_eq!((menu.item, menu.take_request()), (1, None), "still on Undo split");
        act(&mut menu, Action::Up);
        act(&mut menu, Action::Down);
        assert_eq!(menu.label(menu.items()[menu.item]), "Skip split");
    }

    #[test]
    fn left_and_right_switch_the_comparison_on_its_own_item_only() {
        let mut menu = over_a_run([true; 3]);
        act(&mut menu, Action::Right);
        assert_eq!(menu.take_request(), None);
        assert_eq!(menu.hints().len(), 2);
        menu.item = 5;
        assert_eq!(menu.label(Item::Timer), "Hide timer");
        for action in [Action::Left, Action::Right] {
            act(&mut menu, action);
            assert_eq!(menu.take_request(), None);
        }
        assert_eq!(menu.hints().len(), 2);
        act(&mut menu, Action::Down);
        assert_eq!(menu.label(menu.items()[menu.item]), "Compare against");
        assert_eq!(menu.hints().len(), 3);
        act(&mut menu, Action::Right);
        let sum_of_best = Some(Request::CompareWith(Comparison::SumOfBest));
        assert_eq!(menu.take_request(), sum_of_best);
        menu.set_run(RunInfo {
            comparison: Comparison::SumOfBest,
            ..run_info([true; 3])
        });
        for action in [Action::Left, Action::Confirm] {
            act(&mut menu, action);
            let personal_best = Some(Request::CompareWith(Comparison::PersonalBest));
            assert_eq!(menu.take_request(), personal_best);
        }
    }

    #[test]
    fn a_run_on_a_core_without_states_greys_only_those_items() {
        let menu = over_a_run([true; 3]).with_capabilities(false, true);
        let greyed = |&&item: &&Item| !menu.available[menu.items().iter().position(|i| *i == item).unwrap()];
        let greyed: Vec<_> = menu.items().iter().filter(greyed).collect();
        assert_eq!(greyed, [&Item::Save, &Item::Load]);
    }

    /// The menu dims the Game but not the splits panel, except under the slots, which reach over it.
    /// A click anywhere on the comparison's row switches it, and one on the timer's row hides it.
    #[test]
    fn the_splits_panel_stays_bright_beside_the_list() {
        use crate::ui::gfx::tests::{Shot, offscreen_canvas};
        use crate::ui::text::Fonts;

        let _serial = crate::libretro::tests::serial();
        let dir = tempfile::TempDir::new().unwrap();
        let (_sdl, canvas) = offscreen_canvas(1280, 720);
        let creator = canvas.texture_creator();
        let mut gfx = Gfx::new(canvas, &creator, Fonts::new().unwrap());
        gfx.fit();
        let mut menu = over_a_run([true; 3]);
        let mut brightness = |menu: &mut PauseMenu| {
            gfx.clear(Colour::hex(0xffffff));
            menu.draw(&mut gfx, &Ctx::empty());
            let shot = Shot::take(&mut gfx, dir.path());
            [(958, 700), (961, 700), (1279, 5)].map(|(x, y)| shot.at(x, y)[0])
        };
        let dimmed = (255.0 * (1.0 - BACKDROP)).round() as u8;
        assert_eq!(brightness(&mut menu), [dimmed, 255, 255]);
        menu.open(7);
        assert_eq!(brightness(&mut menu), [dimmed; 3]);

        let (timer, compare) = (menu.row(5), menu.row(6));
        menu.back_to_list();
        let sum_of_best = Request::CompareWith(Comparison::SumOfBest);
        for (row, x, expected) in [
            (compare, compare.x + 40.0, sum_of_best),
            (compare, compare.x + compare.w - 40.0, sum_of_best),
            (timer, timer.x + timer.w - 40.0, Request::ShowPanel(false)),
        ] {
            let click = Input::Pointer(Pointer::Click { x, y: row.y + 20.0 });
            menu.handle(click, &mut Ctx::empty());
            assert_eq!(menu.take_request(), Some(expected));
        }
    }

    /// ADR 0020: over a Game on a 1920×1200 window, the Pause Menu fills the screen like every
    /// other menu (ADR 0018): its backdrop dims the whole window, its side panel runs from the top
    /// to the hint bar, and the hint bar sits at the very bottom.
    #[test]
    fn the_pause_menu_fills_a_tall_window_over_a_game() {
        use crate::ui::chrome::{self, HINTBAR_H};
        use crate::ui::gfx::tests::{Shot, offscreen_canvas};
        use crate::ui::input::{ButtonStyle, InputKind};
        use crate::ui::text::Fonts;

        let _serial = crate::libretro::tests::serial();
        let dir = tempfile::TempDir::new().unwrap();
        let (_sdl, canvas) = offscreen_canvas(1920, 1200);
        let creator = canvas.texture_creator();
        let mut gfx = Gfx::new(canvas, &creator, Fonts::new().unwrap());
        gfx.fit();
        assert_eq!(ui::h(), 1200.0, "the canvas is as tall as the window");
        // The picture of a Game filling the window, then the Pause Menu and its hint bar, as
        // `app.rs` draws them.
        gfx.clear(Colour::hex(0xffffff));
        let mut menu = PauseMenu::new("Chrono Trigger", "SNES · 0h 01m played".into(), vec![None]);
        menu.draw(&mut gfx, &Ctx::empty());
        let hints = menu.hints();
        chrome::hintbar(
            &mut gfx,
            &hints,
            InputKind::Keyboard,
            ButtonStyle::default(),
            None,
        );
        let shot = Shot::take(&mut gfx, dir.path());
        assert_eq!((shot.w, shot.h), (1920, 1200), "the shot is the whole window");
        let dimmed = Colour::hex(0xffffff).r as f32 * (1.0 - BACKDROP);
        let is_dimmed = |x, y| shot.at(x, y).iter().all(|&c| (c as f32 - dimmed).abs() <= 2.0);
        let above_bar = 1199 - HINTBAR_H as u32 - 2;
        for (x, y) in [(1000, 0), (1919, 0), (1000, 600), (1919, above_bar)] {
            assert!(is_dimmed(x, y), "dimmed at ({x}, {y}): {:?}", shot.at(x, y));
        }
        // The side panel runs the whole height, from the window's top to the hint bar.
        let panel = shot.at(300, 600);
        assert_ne!(panel, shot.at(1000, 600), "the panel");
        for y in [0, 30, 1100, above_bar] {
            assert_eq!(shot.at(300, y), panel, "the panel at y {y}");
        }
        // The hint bar at the very bottom of the window, across its width.
        for (x, y) in [
            (300, 1199),
            (1000, 1199),
            (1919, 1199),
            (1000, 1199 - HINTBAR_H as u32 + 4),
        ] {
            assert!(
                !is_dimmed(x, y),
                "the hint bar at ({x}, {y}): {:?}",
                shot.at(x, y)
            );
            assert_ne!(shot.at(x, y), panel, "the hint bar, not the panel, at ({x}, {y})");
        }
    }
}
