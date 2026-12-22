//! Changing the timer's [`Bindings`] (Settings → Speedrun controls, FR-RUN-5): which keys and
//! buttons may be the timer's, and the names they are stored under.

use sdl3::gamepad::Button as Pad;
use sdl3::keyboard::{Keycode, Scancode};

use super::live::{Bindings, Control};
use crate::ui::input::{ButtonStyle, InputKind, button_action, glyph_label};

/// The keys no control can have: Esc opens the Pause Menu, the others work it, where the timer goes
/// on reading its keys, and F11 is fullscreen.
const RESERVED_KEYS: [Scancode; 10] = [
    Scancode::Escape,
    Scancode::F11,
    Scancode::Up,
    Scancode::Down,
    Scancode::Left,
    Scancode::Right,
    Scancode::Return,
    Scancode::KpEnter,
    Scancode::Space,
    Scancode::Backspace,
];

/// The buttons that can't split, for the same reasons: Guide opens the Pause Menu, as Start does
/// with Select, and the others work it in every button style.
const RESERVED_BUTTONS: [Pad; 8] = [
    Pad::Guide,
    Pad::Start,
    Pad::South,
    Pad::East,
    Pad::DPadUp,
    Pad::DPadDown,
    Pad::DPadLeft,
    Pad::DPadRight,
];

/// Why a key or button can't be a control's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    Reserved,
    /// Another control has the key.
    Taken(Control),
}

impl Bindings {
    pub fn key(&self, control: Control) -> Scancode {
        let bound = self.keys.iter().find(|(_, c)| *c == control);
        bound.expect("every control has a key").0
    }

    fn put(&mut self, control: Control, key: Scancode) {
        for (old, c) in &mut self.keys {
            if *c == control {
                *old = key;
            }
        }
    }

    /// Gives `control` the key `key`, unless that is refused.
    pub fn set_key(&mut self, control: Control, key: Scancode) -> Result<(), Refusal> {
        // A key SDL has no name of its own for couldn't be stored.
        if RESERVED_KEYS.contains(&key) || Scancode::from_name(key.name()) != Some(key) {
            return Err(Refusal::Reserved);
        }
        if let Some(&(_, other)) = self.keys.iter().find(|(k, c)| *k == key && *c != control) {
            return Err(Refusal::Taken(other));
        }
        self.put(control, key);
        Ok(())
    }

    /// Makes `button` the controller's Split button, unless that is refused.
    pub fn set_pad_split(&mut self, button: Pad) -> Result<(), Refusal> {
        if RESERVED_BUTTONS.contains(&button) {
            return Err(Refusal::Reserved);
        }
        self.pad_split = button;
        Ok(())
    }

    /// The bindings as stored: `key` gives each control's stored key by name and `pad` is the
    /// stored button's. One that is missing, unknown or reserved is that control's default. Two
    /// controls never share a key: one that isn't on its default then goes back to it.
    pub fn from_stored(key: impl Fn(Control) -> Option<String>, pad: Option<String>) -> Bindings {
        let defaults = Bindings::default();
        let mut bindings = defaults;
        for (default, control) in defaults.keys {
            let stored = key(control).and_then(|name| Scancode::from_name(&name));
            let usable = stored.filter(|k| !RESERVED_KEYS.contains(k));
            bindings.put(control, usable.unwrap_or(default));
        }
        while let Some(control) = bindings.sharing(&defaults) {
            bindings.put(control, defaults.key(control));
        }
        if let Some(button) = pad.and_then(|name| Pad::from_string(&name)) {
            // A reserved one changes nothing.
            let _ = bindings.set_pad_split(button);
        }
        bindings
    }

    /// The last control that shares its key and isn't on its default. The defaults all differ, so
    /// there is one whenever a key is shared.
    fn sharing(&self, defaults: &Bindings) -> Option<Control> {
        let shared = |key| self.keys.iter().filter(|(k, _)| *k == key).count() > 1;
        let moved = |&&(key, control): &&(Scancode, Control)| shared(key) && key != defaults.key(control);
        self.keys.iter().rev().find(moved).map(|(_, control)| *control)
    }
}

/// The key as the player's keyboard layout names it, e.g. "Numpad 1".
pub fn key_name(key: Scancode) -> String {
    let code = Keycode::from_scancode(key, sdl3::sys::keycode::SDL_KMOD_NONE, false);
    let name = code.map(Keycode::name).filter(|name| !name.is_empty());
    let name = name.unwrap_or_else(|| key.name().to_owned());
    name.replace("Keypad", "Numpad")
}

/// The button as the menus name it in `style`, or as such a controller labels it.
pub fn pad_name(button: Pad, style: ButtonStyle) -> &'static str {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::input::{ALL_BUTTONS, EXTRA_BUTTONS};

    fn stored(keys: &[(Control, &str)], pad: Option<&str>) -> Bindings {
        let key = |control| {
            keys.iter()
                .find(|(c, _)| *c == control)
                .map(|(_, k)| k.to_string())
        };
        Bindings::from_stored(key, pad.map(str::to_owned))
    }

    #[test]
    fn reserved_and_taken_keys_and_buttons_are_refused() {
        let mut b = Bindings::default();
        for key in RESERVED_KEYS {
            assert_eq!(b.set_key(Control::Split, key), Err(Refusal::Reserved));
        }
        let taken = Err(Refusal::Taken(Control::Undo));
        assert_eq!(b.set_key(Control::Split, Scancode::Kp8), taken);
        for button in RESERVED_BUTTONS {
            assert_eq!(b.set_pad_split(button), Err(Refusal::Reserved));
        }
        assert_eq!(b, Bindings::default());
        assert_eq!(b.set_key(Control::Undo, Scancode::Kp8), Ok(()), "its own key");
        assert_eq!(b.set_pad_split(Pad::Back), Ok(()), "Select is allowed");
    }

    #[test]
    fn a_stored_value_that_cant_be_used_is_that_controls_default_alone() {
        for bad in ["no such key", "", "a\0b", "Escape"] {
            let b = stored(&[(Control::Split, bad), (Control::Reset, "R")], Some("back"));
            assert_eq!(b.key(Control::Split), Scancode::Kp1, "{bad:?}");
            assert_eq!((b.key(Control::Reset), b.pad_split), (Scancode::R, Pad::Back));
        }
        for bad in ["turbo", "guide", "", "a\0b"] {
            let b = stored(&[(Control::Skip, "K")], Some(bad));
            assert_eq!((b.key(Control::Skip), b.pad_split), (Scancode::K, Pad::Misc1));
        }
    }

    #[test]
    fn every_button_that_can_split_is_read_back_from_its_stored_name() {
        for button in ALL_BUTTONS.into_iter().chain(EXTRA_BUTTONS) {
            let mut b = Bindings::default();
            if b.set_pad_split(button).is_ok() {
                assert_eq!(stored(&[], Some(&button.string())), b);
            }
        }
    }

    #[test]
    fn stored_controls_never_share_a_key() {
        let b = stored(&[(Control::Split, "?"), (Control::Undo, "Keypad 1")], None);
        assert_eq!(b, Bindings::default());
        let b = stored(&[(Control::Split, "R"), (Control::Undo, "R")], None);
        assert_eq!(
            (b.key(Control::Split), b.key(Control::Undo)),
            (Scancode::R, Scancode::Kp8)
        );
    }
}
