//! Step 2, "Install the emulators": the Standalone Emulator each ticked External System needs and
//! whether it is installed, with the command that installs the missing ones. It is passed over
//! when no External System is ticked.

use std::time::{Duration, Instant};

use super::{Button, CONTENT_Y, Go, Model, Step, draw_state};
use crate::ctx::Ctx;
use crate::emulators::{self, Emulator};
use crate::systems::System;
use crate::ui::bay::Palette;
use crate::ui::desk::{self, BUTTON_GAP};
use crate::ui::gfx::Gfx;
use crate::ui::input::{Action, Input, Pointer};
use crate::ui::lcd::{Icon, Lcd};
use crate::ui::nav::Hint;
use crate::ui::{Rect, hit};

/// How long "Copied" shows on the Copy button, as on the missing-emulator notice (US-39).
const FEEDBACK: Duration = Duration::from_secs(2);
/// The rows of emulators, two next to each other.
const COLS: usize = 2;
const GAP: f32 = 13.0;
const ROW_H: f32 = 74.0;

/// Where row `i` is.
fn row(i: usize) -> Rect {
    let w = (desk::WIDTH - (COLS - 1) as f32 * GAP) / COLS as f32;
    let (row, col) = (i / COLS, i % COLS);
    let x = desk::LEFT + col as f32 * (w + GAP);
    Rect::new(x, CONTENT_Y + row as f32 * (ROW_H + GAP), w, ROW_H)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Focus {
    Copy,
    Check,
    Button(Button),
}

pub struct Install {
    focus: Focus,
    /// The command that installs the missing emulators, as last checked; `None` when none are.
    command: Option<String>,
    /// When Copy was last pressed, for its "Copied" feedback.
    copied: Option<Instant>,
    /// Where Copy and Check again were drawn, for the mouse.
    hits: Vec<(Rect, Focus)>,
}

impl Install {
    pub fn new() -> Install {
        Install {
            focus: Focus::Copy,
            command: None,
            copied: None,
            hits: Vec::new(),
        }
    }

    /// Re-detects the installed emulators, which `app.rs` doesn't do without a Config.
    fn check(&mut self, model: &Model, ctx: &mut Ctx) {
        ctx.emulators = (ctx.detect_emulators)();
        self.command = install_command(model, &ctx.emulators);
        if self.command.is_none() && matches!(self.focus, Focus::Copy | Focus::Check) {
            self.focus = Focus::Button(Button::Continue);
        }
    }

    fn move_focus(&mut self, action: Action) {
        self.focus = match (self.focus, action) {
            (Focus::Copy, Action::Right) => Focus::Check,
            (Focus::Check, Action::Left) => Focus::Copy,
            (Focus::Copy | Focus::Check, Action::Down) => Focus::Button(Button::Continue),
            (Focus::Button(Button::Back), Action::Right) => Focus::Button(Button::Continue),
            (Focus::Button(Button::Continue), Action::Left) => Focus::Button(Button::Back),
            (Focus::Button(_), Action::Up) if self.command.is_some() => Focus::Copy,
            (focus, _) => focus,
        };
    }

    fn confirm(&mut self, model: &Model, ctx: &mut Ctx) -> Go {
        match self.focus {
            Focus::Copy => {
                if let Some(command) = &self.command {
                    ctx.clipboard_request = Some(command.clone());
                    self.copied = Some(Instant::now());
                }
            }
            Focus::Check => self.check(model, ctx),
            Focus::Button(Button::Back) => return Go::Back,
            Focus::Button(Button::Continue) => return Go::Next,
        }
        Go::Stay
    }
}

/// The ticked External Systems with their Standalone Emulators, in System Order.
fn external(model: &Model) -> impl Iterator<Item = (&'static System, &'static Emulator)> + '_ {
    model
        .ticked()
        .filter_map(|system| Some((system, emulators::for_system(system)?)))
}

/// The command that installs the ticked Systems' missing emulators, each once and in System Order;
/// `None` when none are missing.
fn install_command(model: &Model, installed: &emulators::Emulators) -> Option<String> {
    let mut ids: Vec<&str> = Vec::new();
    for (system, _) in external(model) {
        if let Some(emulator) = installed.missing(system)
            && !ids.contains(&emulator.flatpak_id)
        {
            ids.push(emulator.flatpak_id);
        }
    }
    (!ids.is_empty()).then(|| format!("flatpak install flathub {}", ids.join(" ")))
}

impl Step for Install {
    fn title(&self) -> &'static str {
        "Install the emulators"
    }

    fn explanation(&self) -> &'static str {
        "These Systems run in their own emulator. You can go on now and install them later: \
         Systems shows what is missing."
    }

    fn applies(&self, model: &Model) -> bool {
        external(model).next().is_some()
    }

    fn enter(&mut self, model: &Model, ctx: &mut Ctx) {
        self.copied = None;
        self.check(model, ctx);
    }

    fn can_continue(&self, _: &Model) -> bool {
        true
    }

    fn handle(&mut self, input: Input, model: &mut Model, ctx: &mut Ctx) -> Go {
        match input {
            Input::Action(Action::Options) => self.check(model, ctx),
            Input::Action(Action::Confirm) => return self.confirm(model, ctx),
            Input::Action(action) if action.is_direction() => self.move_focus(action),
            Input::Pointer(Pointer::Move { x, y }) => {
                if let Some(focus) = hit(&self.hits, x, y) {
                    self.focus = focus;
                }
            }
            Input::Pointer(Pointer::Click { x, y }) => {
                if let Some(focus) = hit(&self.hits, x, y) {
                    self.focus = focus;
                    return self.confirm(model, ctx);
                }
            }
            _ => {}
        }
        Go::Stay
    }

    fn draw(&mut self, gfx: &mut Gfx<'_>, model: &Model, ctx: &Ctx, look: Palette) {
        let mut y = CONTENT_Y;
        for (i, (system, emulator)) in external(model).enumerate() {
            let r = row(i);
            let missing = ctx.emulators.missing(system).is_some();
            let state = if missing { "Not installed" } else { "Installed" };
            let names = (system.colour, system.name, emulator.name);
            draw_state(gfx, r, look, false, names, (state, missing));
            y = r.y + r.h;
        }
        y += 34.0;
        self.hits.clear();
        let place = (desk::LEFT, y);
        let Some(command) = &self.command else {
            let text = "Everything is installed.";
            desk::lines(gfx, place, desk::WIDTH, 1, desk::lead(look), text);
            return;
        };
        let text = "Run this once in a terminal, then check again:";
        let y = desk::lines(gfx, place, desk::WIDTH, 1, desk::lead(look), text);
        let r = Rect::new(desk::LEFT, y + 14.0, desk::WIDTH, 0.0);
        let note = desk::note(gfx, r, look, command);
        let copied = self.copied.is_some_and(|at| at.elapsed() < FEEDBACK);
        let labels = [
            (if copied { "Copied" } else { "Copy" }, Focus::Copy),
            ("Check again", Focus::Check),
        ];
        let mut x = desk::LEFT;
        for (label, focus) in labels {
            let at = (x, note.y + note.h + 22.0);
            let r = desk::button(gfx, at, look, label, self.focus == focus);
            x += r.w + BUTTON_GAP;
            self.hits.push((r, focus));
        }
    }

    fn lcd(&self, model: &Model, ctx: &Ctx) -> Lcd {
        let missing = external(model).filter(|(system, _)| ctx.emulators.missing(system).is_some());
        match missing.count() {
            0 => Lcd::icon(Icon::Tick, "All set", ""),
            n => Lcd::icon(Icon::Chip, format!("{n} to install"), ""),
        }
    }

    fn watched(&self) -> Option<(f32, f32)> {
        let (r, _) = self.hits.iter().find(|(_, focus)| *focus == self.focus)?;
        Some((r.x + r.w / 2.0, r.y + r.h / 2.0))
    }

    fn hints(&self, _: &Model) -> Vec<Hint> {
        let a = match self.focus {
            Focus::Copy => "Copy",
            Focus::Check => "Check again",
            Focus::Button(Button::Back) => "Back",
            Focus::Button(Button::Continue) => "Continue",
        };
        let mut hints = vec![Hint::new(&[Action::Confirm], a)];
        if self.command.is_some() {
            hints.push(Hint::new(&[Action::Options], "Check again"));
        }
        hints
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
    use std::cell::Cell;
    use std::path::PathBuf;
    use std::rc::Rc;

    use super::super::Setup;
    use super::super::tests::act;
    use super::*;
    use crate::emulators::Emulators;
    use crate::systems::SYSTEMS;
    use crate::ui::nav::{Screen, Transition};

    /// Setup on step 1 with `ids` ticked.
    fn ticking(ids: &[&str]) -> Setup {
        let mut setup = Setup::new(PathBuf::from("/g"));
        for (i, system) in SYSTEMS.iter().enumerate() {
            setup.model.ticked[i] = ids.contains(&system.id);
        }
        setup
    }

    /// A Ctx whose detector finds `installed` and counts how often it was asked, never running
    /// `flatpak`.
    fn detecting(installed: &'static [&'static str]) -> (Ctx, Rc<Cell<usize>>) {
        let mut ctx = Ctx::empty();
        let calls = Rc::new(Cell::new(0));
        let counter = Rc::clone(&calls);
        ctx.detect_emulators = Box::new(move || {
            counter.set(counter.get() + 1);
            Emulators::from_installed(installed.iter().copied())
        });
        (ctx, calls)
    }

    #[test]
    fn the_step_is_passed_over_both_ways_without_an_external_system() {
        let (mut ctx, calls) = detecting(&[]);
        let mut setup = ticking(&["nes", "gc", "wii", "psp"]);
        act(&mut setup, &mut ctx, Action::Settings);
        assert_eq!(setup.step(), 3, "on to Make your folders");
        act(&mut setup, &mut ctx, Action::Back);
        assert_eq!(setup.step(), 1);
        assert_eq!(calls.get(), 0, "never shown, so never detected");

        let mut setup = ticking(&["nes", "wiiu"]);
        act(&mut setup, &mut ctx, Action::Settings);
        assert_eq!(setup.step(), 2, "Wii U needs Cemu");
    }

    #[test]
    fn the_command_lists_each_missing_emulator_once_in_system_order() {
        let setup = ticking(&["nes", "gc", "wii", "wiiu", "3ds", "switch", "ps2", "ps3", "ps4"]);
        let installed = Emulators::from_installed(["net.shadps4.shadPS4"]);
        assert_eq!(
            install_command(&setup.model, &installed).as_deref(),
            Some("flatpak install flathub info.cemu.Cemu net.rpcs3.RPCS3"),
            "GameCube, Wii, PS2, 3DS and Switch play in Panthalassa"
        );
    }

    #[test]
    fn with_nothing_missing_there_is_no_command() {
        let setup = ticking(&["wiiu", "ps3"]);
        let installed = Emulators::from_installed(["info.cemu.Cemu", "net.rpcs3.RPCS3"]);
        assert_eq!(install_command(&setup.model, &installed), None);

        let (mut ctx, _) = detecting(&["info.cemu.Cemu", "net.rpcs3.RPCS3"]);
        let mut setup = ticking(&["wiiu", "ps3"]);
        act(&mut setup, &mut ctx, Action::Settings);
        assert!(!setup.hints().iter().any(|h| h.text == "Check again"));
        assert!(setup.hints().iter().any(|h| h.text == "Continue"));
        act(&mut setup, &mut ctx, Action::Confirm);
        assert_eq!(ctx.clipboard_request, None, "there is no Copy");
        assert_eq!(setup.step(), 3, "A is on Continue");
    }

    #[test]
    fn copy_asks_for_the_command_on_the_clipboard() {
        let (mut ctx, _) = detecting(&["info.cemu.Cemu"]);
        let mut setup = ticking(&["wiiu", "switch", "ps3"]);
        act(&mut setup, &mut ctx, Action::Settings);
        assert!(
            setup.hints().iter().any(|h| h.text == "Copy"),
            "Copy has focus first"
        );
        act(&mut setup, &mut ctx, Action::Confirm);
        assert_eq!(
            ctx.clipboard_request.as_deref(),
            Some("flatpak install flathub net.rpcs3.RPCS3")
        );
        assert_eq!(setup.step(), 2);
    }

    #[test]
    fn entering_the_step_and_check_again_detect_the_emulators() {
        let (mut ctx, calls) = detecting(&["net.rpcs3.RPCS3"]);
        let mut setup = ticking(&["ps3", "ps4"]);
        act(&mut setup, &mut ctx, Action::Settings);
        assert_eq!(calls.get(), 1);
        assert_eq!(ctx.emulators, Emulators::from_installed(["net.rpcs3.RPCS3"]));
        act(&mut setup, &mut ctx, Action::Options);
        assert_eq!(calls.get(), 2, "Y");
        act(&mut setup, &mut ctx, Action::Right);
        act(&mut setup, &mut ctx, Action::Confirm);
        assert_eq!(calls.get(), 3, "A on Check again");
        assert_eq!(ctx.clipboard_request, None);
        act(&mut setup, &mut ctx, Action::Back);
        act(&mut setup, &mut ctx, Action::Settings);
        assert_eq!(calls.get(), 4, "entering it again");
    }

    #[test]
    fn continue_works_with_emulators_missing() {
        let (mut ctx, _) = detecting(&[]);
        let mut setup = ticking(&["wiiu"]);
        act(&mut setup, &mut ctx, Action::Settings);
        assert!(matches!(
            act(&mut setup, &mut ctx, Action::Settings),
            Transition::None
        ));
        assert_eq!(setup.step(), 3);

        act(&mut setup, &mut ctx, Action::Back);
        assert_eq!(setup.step(), 2);
        act(&mut setup, &mut ctx, Action::Down);
        act(&mut setup, &mut ctx, Action::Confirm);
        assert_eq!(setup.step(), 3, "A on the Continue button");
    }
}
