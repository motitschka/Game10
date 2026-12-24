//! The Pause Menu over a running Game (FR-EMB-3, FR-EMB-4, FR-EMB-5): the shark sleeps while the Game
//! waits on its handheld, and the choices are at the right, after `pause` in
//! `design/panthalassa/32-checker-bay-screens.js`. It only decides what the player asked for; the
//! session beneath it carries out saving, loading and quitting (see `session::sdl`).

use crate::ctx::Ctx;
use crate::screens::behind::{self, Fold, middle_dy};
use crate::session::states::{Rgb, SLOTS};
use crate::ui::bay::{Palette, names, words};
use crate::ui::cover::ellipsize;
use crate::ui::desk::{self, Words};
use crate::ui::gfx::{Align, Gfx};
use crate::ui::input::{Action, Input, Pointer};
use crate::ui::lcd::{Lcd, Paused};
use crate::ui::nav::{Covers, Hint, Screen, Transition};
use crate::ui::text::Weight;
use crate::ui::{Rect, hit};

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

const ITEMS: [&str; 5] = [
    "Resume",
    "Save state",
    "Load state",
    "Restart game",
    "Quit to library",
];
const RESTART_TITLE: &str = "Restart the Game?";
const RESTART_BODY: &str = "Progress since your last save is lost. Your In-game Save and Save States stay.";
const THUMB_KEYS: [&str; SLOTS] = ["pause-slot-1", "pause-slot-2", "pause-slot-3"];
/// Where the words and the rows start on the 1080 design, and how wide they are.
const X: f32 = 1070.0;
const TOP: f32 = 155.0;
const ROOM: f32 = 780.0;
const SLOT_GAP: f32 = 18.0;

struct Slot {
    /// `None` when empty.
    when: Option<String>,
    has_thumb: bool,
    error: Option<&'static str>,
}

pub struct PauseMenu {
    /// Which of [`ITEMS`] can be chosen: a Core without states has no Save state or Load state,
    /// and one that can't restart has no Restart game (see [`PauseMenu::with_capabilities`]).
    available: [bool; ITEMS.len()],
    /// Why some items can't be chosen, shown under the list.
    unavailable_note: Option<&'static str>,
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
    /// The Game on the handheld, and its last picture until that is handed to `Gfx`.
    paused: Paused,
    picture: Option<Rgb>,
    /// The picture's way from the window to the handheld, and for how many seconds it has been on it.
    fold: Option<Fold>,
    folded: f32,
}

impl PauseMenu {
    pub fn new(title: &str, meta: String, slots: Vec<Option<SlotInfo>>) -> PauseMenu {
        let mut menu = PauseMenu {
            available: [true; ITEMS.len()],
            unavailable_note: None,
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
            paused: Paused::new(title, 1.0),
            picture: None,
            fold: None,
            folded: 0.0,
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
        self.available[1] = states;
        self.available[2] = states;
        self.available[3] = resets;
        self.unavailable_note = match (states, resets) {
            (true, true) => None,
            (false, false) => Some("This System's Core can't save states or restart a game."),
            (false, true) => Some("This System's Core can't save states."),
            (true, false) => Some("This System's Core can't restart a game."),
        };
        self
    }

    /// The same menu with the Game's last `picture` on the handheld, which gets there by `fold`.
    pub fn with_picture(mut self, picture: Rgb, fold: Fold) -> PauseMenu {
        self.paused = fold.paused.clone();
        self.fold = Some(fold);
        self.picture = Some(picture);
        self
    }

    /// For how many seconds the Game's picture has been on its way to the handheld: 0 while the window
    /// shows it, and without animations.
    pub fn folded(&self) -> f32 {
        self.folded
    }

    /// The available item after `from` in direction `step` (±1), or `from` when there is none.
    fn next_available(&self, from: usize, step: isize) -> usize {
        let mut i = from as isize + step;
        while (0..ITEMS.len() as isize).contains(&i) {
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
        match item {
            0 => return Transition::Pop,
            1 => {
                self.view = View::Save;
                self.slot = Some(0);
            }
            2 => {
                self.view = View::Load;
                self.slot = (0..SLOTS).find(|&i| self.selectable(i));
            }
            3 => {
                self.view = View::ConfirmRestart;
                self.restart_focused = false;
            }
            _ => self.request = Some(Request::Quit),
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

    /// The "Restart the Game?" dialog, over the Pause Menu's list.
    fn draw_restart_confirm(&mut self, gfx: &mut Gfx<'_>, look: Palette) {
        let room = desk::dialog(gfx, look, ("", RESTART_TITLE, RESTART_BODY), desk::BUTTON_H);
        let chosen = usize::from(self.restart_focused);
        let places = desk::buttons(gfx, (room.x, room.y), look, &["Cancel", "Restart"], chosen, 0.0);
        self.confirm_hits = places.into_iter().zip([false, true]).collect();
    }
}

impl Screen for PauseMenu {
    fn title(&self) -> &str {
        &self.title
    }

    fn is_modal(&self) -> bool {
        true
    }

    fn covers(&self) -> Covers {
        Covers::All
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
        if let Some(picture) = self.picture.take() {
            gfx.set_image(Paused::IMAGE, Some(&picture));
        }
        let moment = ctx.behind.paused(ctx, false);
        if ctx.animate && gfx.has_scene() {
            self.folded = (self.folded + moment.dt).min(Fold::LASTS);
        } else {
            self.fold = None;
        }
        let fold = self.fold.as_ref().filter(|_| self.folded < Fold::LASTS);
        let paused = if fold.is_some() {
            self.paused.away()
        } else {
            self.paused.clone()
        };
        behind::draw_paused(gfx, ctx, &moment.frame, &Lcd::Paused(paused));
        let look = moment.look;
        if let Some(fold) = fold {
            fold.draw(gfx, &moment.frame, self.folded);
        }
        gfx.with_layer(moment.words, |gfx| self.draw_words(gfx, look));
        if self.view == View::ConfirmRestart {
            self.draw_restart_confirm(gfx, look);
        }
    }

    fn hints(&self) -> Vec<Hint> {
        let (confirm, back) = match self.view {
            View::List => ("Select", "Resume"),
            View::Save => ("Save here", "Back"),
            View::Load => ("Load", "Back"),
            View::ConfirmRestart => ("Choose", "Cancel"),
        };
        vec![
            Hint::new(&[Action::Confirm], confirm),
            Hint::new(&[Action::Back], back),
        ]
    }

    fn pause_menu(&mut self) -> Option<&mut PauseMenu> {
        Some(self)
    }
}

impl PauseMenu {
    /// What is at the right: the Game's name over the list, or a question over the slots.
    fn draw_words(&mut self, gfx: &mut Gfx<'_>, look: Palette) {
        self.item_hits.clear();
        self.slot_hits.clear();
        let slots = matches!(self.view, View::Save | View::Load);
        let (lead, title, line) = match self.view {
            View::Save => ("Save state", "Which slot?", "A used slot is replaced."),
            View::Load => (
                "Load state",
                "Which slot?",
                "The Game goes on from there. What isn't saved is lost.",
            ),
            View::List | View::ConfirmRestart => ("Paused", self.title.as_str(), self.meta.as_str()),
        };
        let mut y = TOP + middle_dy();
        let style = words(28, Weight::SemiBold, look.ink);
        let base = gfx.baseline(y, 38.0, style);
        gfx.text(X, base, lead, style, Align::Left);
        y += 38.0;
        let size = 70.0 * (ROOM / gfx.measure(title, names(70, look.ink)).max(1.0)).min(1.0);
        let style = names(size.max(40.0) as u16, look.ink);
        let title = ellipsize(title, ROOM, |s| gfx.measure(s, style));
        let base = gfx.baseline(y, 78.0, style);
        gfx.text(X, base, &title, style, Align::Left);
        y += 78.0;
        let style = words(29, Weight::Bold, look.ink);
        let line = ellipsize(line, ROOM, |s| gfx.measure(s, style));
        let base = gfx.baseline(y, 42.0, style);
        gfx.text(X, base, &line, style, Align::Left);
        y += 42.0 + 24.0;
        if slots {
            self.draw_slots(gfx, look, y);
        } else {
            self.draw_list(gfx, look, y);
        }
    }

    fn draw_list(&mut self, gfx: &mut Gfx<'_>, look: Palette, mut y: f32) {
        for (i, name) in ITEMS.into_iter().enumerate() {
            let r = Rect::new(X, y, ROOM, desk::ROW_H);
            let can = self.available[i];
            desk::faded(gfx, can, |gfx| {
                let on = desk::plate(gfx, r, look, i == self.item);
                let row = Words {
                    name,
                    opens: can && (i == 1 || i == 2),
                    ..Words::default()
                };
                desk::row_words(gfx, r, on, row);
            });
            self.item_hits.push((r, i));
            y += desk::ROW_H + desk::ROW_GAP;
        }
        let style = words(24, Weight::SemiBold, look.ink);
        let help = "Opens with Guide, Select + Start, or Esc";
        for line in self.unavailable_note.into_iter().chain([help]) {
            y = desk::lines(gfx, (X, y + 6.0), ROOM, 2, style, line);
        }
    }

    fn draw_slots(&mut self, gfx: &mut Gfx<'_>, look: Palette, y: f32) {
        let w = (ROOM - 2.0 * SLOT_GAP) / 3.0;
        for (i, key) in THUMB_KEYS.into_iter().enumerate() {
            let r = Rect::new(X + i as f32 * (w + SLOT_GAP), y, w, desk::slot_h(w));
            let slot = &self.slots[i];
            let line = match (slot.error, &slot.when) {
                (Some(error), _) => error,
                (None, Some(when)) => when.as_str(),
                (None, None) if self.view == View::Save => "Save here",
                (None, None) => "Nothing saved",
            };
            let is_full = slot.when.is_some();
            let image = (is_full && slot.has_thumb).then_some(key);
            let empty = if is_full { "No picture" } else { "Empty" };
            let chosen = self.slot == Some(i);
            desk::faded(gfx, self.selectable(i), |gfx| {
                desk::slot(gfx, r, look, chosen, i + 1, (image, empty, line));
            });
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
            "SNES, 1 min played".into(),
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
        assert_eq!(
            ITEMS,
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

    /// ADR 0020: over a Game on a 1920×1200 window, the Pause Menu fills the window like every other
    /// screen (ADR 0018), and nothing of the Game shows round it.
    #[test]
    fn the_pause_menu_fills_a_tall_window_over_a_game() {
        use crate::ui;
        use crate::ui::gfx::tests::{Shot, offscreen_canvas};
        use crate::ui::text::Fonts;
        use crate::ui::theme::Colour;

        let _serial = crate::libretro::tests::serial();
        let dir = tempfile::TempDir::new().unwrap();
        let (_sdl, canvas) = offscreen_canvas(1920, 1200);
        let creator = canvas.texture_creator();
        let mut gfx = Gfx::new(canvas, &creator, Fonts::new().unwrap());
        gfx.fit();
        assert_eq!(ui::h(), 1200.0, "the canvas is as tall as the window");
        // The picture of a Game filling the window, in a colour that the scene hasn't.
        gfx.clear(Colour::hex(0xff00ff));
        let mut menu = PauseMenu::new("Chrono Trigger", "SNES, 1 min played".into(), vec![None]);
        menu.draw(&mut gfx, &Ctx::empty());
        assert_eq!(menu.item_hits.len(), ITEMS.len());
        let shot = Shot::take(&mut gfx, dir.path());
        assert_eq!((shot.w, shot.h), (1920, 1200), "the shot is the whole window");
        for (x, y) in [(0, 0), (1919, 0), (1000, 600), (0, 1199), (1919, 1199)] {
            assert_ne!(shot.at(x, y)[..3], [255, 0, 255], "the Game shows at ({x}, {y})");
        }
    }
}
