//! Settings → Speedrun controls (FR-RUN-5), after `screen_settings_speedrun_controls` in
//! `design/generate_mockups.py`: the timer's four keys, the controller's Split button, and Reset to
//! defaults. Confirm on a key or the button opens [`Capture`], which waits for the new one.

use sdl3::gamepad::Button as Pad;
use sdl3::keyboard::{Keycode, Scancode};

use super::{Row, Section};
use crate::ctx::Ctx;
use crate::screens::message::{PANEL_W, dim, panel};
use crate::speedrun::bindings::Refusal;
use crate::speedrun::live::{Bindings, Control};
use crate::ui::gfx::{Align, Gfx, TextStyle};
use crate::ui::input::{Action, ButtonStyle, Input, InputKind, Pointer, Press, button_action, glyph_label};
use crate::ui::nav::{Hint, Screen, Transition};
use crate::ui::text::Weight;
use crate::ui::theme::{MUTED, TEXT, WARN};

const PAD_ROW: usize = 4;
const RESET_ROW: usize = 5;

fn control_name(control: Control) -> &'static str {
    match control {
        Control::Split => "Split",
        Control::Undo => "Undo split",
        Control::Skip => "Skip split",
        Control::Reset => "Reset",
    }
}

/// The key as the player's keyboard layout names it, e.g. "Numpad 1".
fn key_name(key: Scancode) -> String {
    let code = Keycode::from_scancode(key, sdl3::sys::keycode::SDL_KMOD_NONE, false);
    let name = code.map(Keycode::name).filter(|name| !name.is_empty());
    let name = name.unwrap_or_else(|| key.name().to_owned());
    name.replace("Keypad", "Numpad")
}

/// The button as the menus name it in `style`, or as such a controller labels it.
fn pad_name(button: Pad, style: ButtonStyle) -> &'static str {
    if let Some(action) = button_action(style, button) {
        return glyph_label(action, InputKind::Controller, style);
    }
    match (button, style) {
        (Pad::Misc1, ButtonStyle::Nintendo) => "Capture",
        (Pad::Misc1, ButtonStyle::Xbox) => "Share",
        // A DualSense's; its Create button is Select.
        (Pad::Misc1, ButtonStyle::PlayStation) => "Mute",
        (Pad::Back, ButtonStyle::Nintendo) => "−",
        (Pad::Back, ButtonStyle::Xbox) => "View",
        (Pad::Back, ButtonStyle::PlayStation) => "Share / Create",
        (Pad::RightStick, _) => "R3",
        (Pad::Touchpad, _) => "Touchpad",
        (Pad::RightPaddle1, _) => "Right paddle 1",
        (Pad::RightPaddle2, _) => "Right paddle 2",
        (Pad::LeftPaddle1, _) => "Left paddle 1",
        (Pad::LeftPaddle2, _) => "Left paddle 2",
        _ => "Extra button",
    }
}

pub struct SpeedrunControls;

impl Section for SpeedrunControls {
    fn name(&self) -> &'static str {
        "Speedrun controls"
    }

    fn rows(&mut self, ctx: &Ctx) -> Vec<Row> {
        let bindings = &ctx.speedrun_controls;
        let keys = bindings.keys.iter().enumerate().map(|(i, &(key, control))| {
            let row = Row::new(control_name(control))
                .value(key_name(key))
                .verb("Change");
            if i == 0 { row.group("Keyboard") } else { row }
        });
        let pad = Row::new("Split")
            .value(pad_name(bindings.pad_split, ctx.button_style))
            .sub("Doesn't reach the Game during a Run · Choose another if your controller has no such button")
            .verb("Change")
            .group("Controller");
        let reset = Row::new("Reset to defaults").verb("Reset");
        keys.chain([pad, reset]).collect()
    }

    fn confirm(&mut self, i: usize, ctx: &mut Ctx) -> Transition {
        let target = match i {
            RESET_ROW => {
                ctx.set_speedrun_controls(Bindings::default());
                return Transition::None;
            }
            PAD_ROW => Target::PadSplit,
            _ => Target::Key(ctx.speedrun_controls.keys[i].1),
        };
        Transition::Push(Box::new(Capture {
            target,
            refused: None,
        }))
    }
}

#[derive(Debug, Clone, Copy)]
enum Target {
    Key(Control),
    PadSplit,
}

/// Waits for the new key or button. One that is refused says why and leaves it waiting. Esc, the
/// controller's Back button and the mouse leave everything as it was.
struct Capture {
    target: Target,
    /// Why the last press wasn't taken.
    refused: Option<String>,
}

impl Capture {
    fn press(&mut self, press: Press, ctx: &mut Ctx) -> Transition {
        let mut bindings = ctx.speedrun_controls;
        let (name, result) = match (press, self.target) {
            (Press::Key(Scancode::Escape), _) => return Transition::Pop,
            (Press::Pad(b), _) if button_action(ctx.button_style, b) == Some(Action::Back) => {
                return Transition::Pop;
            }
            (Press::Key(key), Target::Key(control)) => (key_name(key), bindings.set_key(control, key)),
            (Press::Pad(b), Target::PadSplit) => {
                let name = match b {
                    Pad::Guide => "Guide",
                    _ => pad_name(b, ctx.button_style),
                };
                (name.to_owned(), bindings.set_pad_split(b))
            }
            _ => return Transition::None,
        };
        match result {
            Ok(()) => {
                ctx.set_speedrun_controls(bindings);
                Transition::Pop
            }
            Err(refusal) => {
                self.refused = Some(match refusal {
                    Refusal::Reserved => format!("{name} is kept for Panthalassa's menus. Choose another."),
                    Refusal::Taken(other) => {
                        format!("{name} is already {}. Choose another.", control_name(other))
                    }
                });
                Transition::None
            }
        }
    }
}

impl Screen for Capture {
    fn title(&self) -> &str {
        match self.target {
            Target::Key(Control::Split) => "Press a key for Split",
            Target::Key(Control::Undo) => "Press a key for Undo split",
            Target::Key(Control::Skip) => "Press a key for Skip split",
            Target::Key(Control::Reset) => "Press a key for Reset",
            Target::PadSplit => "Press a controller button for Split",
        }
    }

    fn is_modal(&self) -> bool {
        true
    }

    fn captures(&self) -> bool {
        true
    }

    fn handle(&mut self, input: Input, ctx: &mut Ctx) -> Transition {
        match input {
            Input::Press(press) => self.press(press, ctx),
            // A click on the hint, or anywhere else.
            Input::Action(Action::Back) | Input::Pointer(Pointer::Click { .. } | Pointer::Back) => {
                Transition::Pop
            }
            _ => Transition::None,
        }
    }

    fn draw(&mut self, gfx: &mut Gfx<'_>, _: &Ctx) {
        dim(gfx);
        let p = panel(gfx, 200.0);
        let middle = p.x + PANEL_W / 2.0;
        let title = TextStyle::new(34, Weight::Bold, TEXT);
        gfx.text(middle, p.y + 92.0, self.title(), title, Align::Centre);
        let (line, ink) = match (&self.refused, self.target) {
            (Some(refused), _) => (refused.as_str(), WARN),
            (None, Target::Key(_)) => ("It works during every Run.", MUTED),
            (None, Target::PadSplit) => ("Sticks and triggers can't split.", MUTED),
        };
        let body = TextStyle::new(22, Weight::Regular, ink);
        gfx.text(middle, p.y + 142.0, line, body, Align::Centre);
    }

    fn hints(&self) -> Vec<Hint> {
        vec![Hint::new(&[Action::Back], "Cancel")]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::db::Library;
    use crate::screens::settings::Settings;
    use crate::ui::nav::{Hits, Nav};
    use std::path::PathBuf;

    /// Settings in a Nav over a root screen, with the focus on row `row` of Speedrun controls.
    fn nav(row: usize, ctx: &mut Ctx) -> Nav {
        let mut nav = Nav::single(Box::new(crate::screens::Stub::new("Home")));
        nav.push(Box::new(Settings::new()));
        let downs = |n| std::iter::repeat_n(Action::Down, n);
        for action in downs(7).chain([Action::Right]).chain(downs(row)) {
            send(&mut nav, ctx, Input::Action(action));
        }
        nav
    }

    fn send(nav: &mut Nav, ctx: &mut Ctx, input: Input) {
        nav.handle(input, &Hits::default(), ctx);
    }

    /// Opens row `row`'s capture and presses `press`.
    fn change(row: usize, press: Press, ctx: &mut Ctx) -> Nav {
        let mut nav = nav(row, ctx);
        send(&mut nav, ctx, Input::Action(Action::Confirm));
        assert!(nav.top().captures());
        send(&mut nav, ctx, Input::Press(press));
        nav
    }

    #[test]
    fn a_new_key_and_button_are_saved_and_reset_to_defaults_takes_them_back() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = &mut Ctx::new(Library::open_in(dir.path()).unwrap(), PathBuf::new());
        assert!(!change(0, Press::Key(Scancode::P), ctx).top().captures());
        assert!(!change(PAD_ROW, Press::Pad(Pad::Back), ctx).top().captures());
        let saved = Library::open_in(dir.path()).unwrap().speedrun_controls().unwrap();
        assert_eq!(
            (saved.key(Control::Split), saved.pad_split),
            (Scancode::P, Pad::Back)
        );
        assert_eq!(saved.key(Control::Undo), Scancode::Kp8);
        assert_eq!(saved, ctx.speedrun_controls);

        let mut nav = nav(RESET_ROW, ctx);
        send(&mut nav, ctx, Input::Action(Action::Confirm));
        assert_eq!(ctx.speedrun_controls, Bindings::default());
        assert_eq!(ctx.library.speedrun_controls().unwrap(), Bindings::default());
    }

    #[test]
    fn a_refused_press_changes_nothing_and_keeps_waiting() {
        let ctx = &mut Ctx::empty();
        for (row, press) in [
            (0, Press::Key(Scancode::Kp8)),
            (0, Press::Key(Scancode::Return)),
            (0, Press::Pad(Pad::North)),
            (PAD_ROW, Press::Pad(Pad::Guide)),
            (PAD_ROW, Press::Pad(Pad::East)),
            (PAD_ROW, Press::Key(Scancode::P)),
        ] {
            assert!(change(row, press, ctx).top().captures(), "{press:?}");
            assert_eq!(ctx.speedrun_controls, Bindings::default(), "{press:?}");
        }
        let mut capture = Capture {
            target: Target::Key(Control::Split),
            refused: None,
        };
        capture.press(Press::Key(Scancode::Kp8), ctx);
        let said = capture.refused.unwrap();
        assert_eq!(said, "Numpad 8 is already Undo split. Choose another.");
    }

    #[test]
    fn the_capture_can_be_left_with_a_controller_the_keyboard_or_the_mouse() {
        let ctx = &mut Ctx::empty();
        for style in ButtonStyle::ALL {
            ctx.button_style = style;
            let back = match style {
                ButtonStyle::Nintendo => Pad::South,
                _ => Pad::East,
            };
            for row in [0, PAD_ROW] {
                for press in [Press::Pad(back), Press::Key(Scancode::Escape)] {
                    assert!(!change(row, press, ctx).top().captures(), "{style:?} {press:?}");
                }
                let mut nav = nav(row, ctx);
                send(&mut nav, ctx, Input::Action(Action::Confirm));
                send(&mut nav, ctx, Input::Pointer(Pointer::Click { x: 5.0, y: 5.0 }));
                assert!(!nav.top().captures());
            }
        }
        assert_eq!(ctx.speedrun_controls, Bindings::default());
    }

    #[test]
    fn the_rows_name_the_keys_and_the_button_in_the_button_style() {
        let mut ctx = Ctx::empty();
        let values = |ctx: &Ctx| -> Vec<_> {
            let rows = SpeedrunControls.rows(ctx);
            rows.into_iter().filter_map(|row| row.value).collect()
        };
        let keys = ["Numpad 1", "Numpad 8", "Numpad 2", "Numpad 3"];
        assert_eq!(values(&ctx), [&keys[..], &["Capture"]].concat());
        ctx.button_style = ButtonStyle::Xbox;
        assert_eq!(values(&ctx)[PAD_ROW], "Share");
        ctx.speedrun_controls.pad_split = Pad::West;
        assert_eq!(values(&ctx)[PAD_ROW], "X");
    }
}
