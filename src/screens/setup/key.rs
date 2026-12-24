//! Step 5, "Get covers for your Games": typing a SteamGridDB key, or Skip. The key lives only in the field's buffer until Finish saves it to
//! `secrets.toml`; it never shows beyond its last four characters, and never reaches an error or
//! `Debug` output.

use super::{Button, CONTENT_Y, Go, Model};
use crate::config;
use crate::ctx::Ctx;
use crate::screens::behind::{self, Shown, Typing};
use crate::screens::home::tilde;
use crate::ui::bay::{Palette, words};
use crate::ui::desk;
use crate::ui::gfx::{Align, Gfx};
use crate::ui::input::{Action, Input, InputKind, Pointer, TextInput};
use crate::ui::lcd::{Icon, Lcd};
use crate::ui::nav::Hint;
use crate::ui::text::Weight;
use crate::ui::text_entry::{self, FIELD_H, Outcome, TextEntry, mask};
use crate::ui::{Rect, hit};

/// SteamGridDB's keys are 32 characters; room to spare, so a long paste isn't cut short.
const MAX_KEY_CHARS: usize = 128;
/// What a key with characters no key has gets, without echoing what was typed.
const BAD_KEY: &str = "That isn't a SteamGridDB API key: it has characters keys don't have.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Focus {
    Field,
    Skip,
    Button(Button),
}

pub struct Key {
    focus: Focus,
    /// The key being typed. Never shown beyond `mask`, and cleared when the step is left.
    entry: TextEntry,
    /// Whether the on-screen keyboard is open, for a controller's Confirm on the field.
    keyboard_open: bool,
    /// The field's text when the on-screen keyboard opened, which Cancel puts back. Like `entry`,
    /// never shown, and cleared when the step is left.
    opened_with: String,
    /// Set just before Skip returns `Go::Next`, so `before_finish` saves nothing.
    skip: bool,
    /// Why the key wasn't saved. Never holds any of the key itself.
    error: Option<String>,
    /// `secrets.toml`'s path, with `~` for home.
    secrets: String,
    /// What the player last used, as of the last frame, for the hints and for whether the
    /// keyboard types into the field in place.
    kind: InputKind,
    /// Where the field and Skip were drawn, for the mouse.
    hits: Vec<(Rect, Focus)>,
}

impl Key {
    pub fn new() -> Key {
        Key {
            focus: Focus::Field,
            entry: TextEntry::new("", MAX_KEY_CHARS),
            keyboard_open: false,
            opened_with: String::new(),
            skip: false,
            error: None,
            secrets: String::new(),
            kind: InputKind::Controller,
            hits: Vec::new(),
        }
    }

    fn move_focus(&mut self, action: Action) {
        self.focus = match (self.focus, action) {
            (Focus::Field, Action::Down) => Focus::Button(Button::Continue),
            (Focus::Button(_) | Focus::Skip, Action::Up) => Focus::Field,
            (Focus::Button(Button::Back), Action::Right) => Focus::Skip,
            (Focus::Skip, Action::Right) => Focus::Button(Button::Continue),
            (Focus::Skip, Action::Left) => Focus::Button(Button::Back),
            (Focus::Button(Button::Continue), Action::Left) => Focus::Skip,
            (focus, _) => focus,
        };
    }

    /// Confirm on the focus. On the field it opens the on-screen keyboard: only a controller's
    /// Confirm gets there, since the field is a text field, where the keyboard's Enter is Start.
    fn confirm(&mut self) -> Go {
        match self.focus {
            Focus::Field => {
                self.keyboard_open = true;
                self.opened_with = self.entry.text().to_owned();
            }
            Focus::Skip => {
                self.skip = true;
                return Go::Next;
            }
            Focus::Button(Button::Back) => return Go::Back,
            Focus::Button(Button::Continue) => return Go::Next,
        }
        Go::Stay
    }

    fn icon(&self) -> Lcd {
        if self.entry.text().is_empty() {
            Lcd::icon(Icon::Key, "Your key", "")
        } else {
            Lcd::icon(Icon::Tick, "Your key", "")
        }
    }

    /// Where the key goes.
    fn line(&self) -> String {
        format!("Saved to {}, on this device only.", self.secrets)
    }
}

/// Where the field is.
const FIELD: Rect = Rect::new(desk::LEFT, CONTENT_Y, desk::WIDTH, FIELD_H);

impl super::Step for Key {
    fn title(&self) -> &'static str {
        "Get covers for your Games"
    }

    fn explanation(&self) -> &'static str {
        "A free SteamGridDB key fetches them, or skip this and Games show their title. You find the key at \
         steamgriddb.com, under Profile, Preferences, API."
    }

    fn enter(&mut self, _model: &Model, ctx: &mut Ctx) {
        self.kind = ctx.input_kind;
        self.focus = Focus::Field;
        self.error = None;
        self.skip = false;
        self.keyboard_open = false;
        self.secrets = tilde(
            &config::secrets_path(&ctx.config_path),
            dirs::home_dir().as_deref(),
        );
    }

    fn tick(&mut self, _model: &Model, ctx: &mut Ctx) {
        self.kind = ctx.input_kind;
    }

    fn leave(&mut self) {
        self.entry = TextEntry::new("", MAX_KEY_CHARS);
        self.opened_with.clear();
        self.keyboard_open = false;
        self.skip = false;
        self.error = None;
    }

    fn can_continue(&self, _model: &Model) -> bool {
        true
    }

    /// Checks a field with text with `parse_api_key`; a bad key shows why and stays. An empty
    /// field, or Skip, finishes with no key: `before_finish` sees `skip` or an empty field either
    /// way, and saves nothing.
    fn before_finish(&mut self, _model: &Model, ctx: &mut Ctx) -> Result<(), String> {
        if self.skip {
            return Ok(());
        }
        match config::parse_api_key(self.entry.text()) {
            Ok(None) => Ok(()),
            Ok(Some(key)) => config::save_api_key(&ctx.config_path, Some(&key))
                .map_err(|e| format!("Can't save the key: {e}")),
            Err(_) => Err(BAD_KEY.to_owned()),
        }
    }

    fn handle(&mut self, input: Input, _model: &mut Model, _ctx: &mut Ctx) -> Go {
        if self.keyboard_open {
            match self.entry.handle(input) {
                Outcome::Submit => {
                    self.keyboard_open = false;
                    self.opened_with.clear();
                }
                Outcome::Cancel => {
                    self.keyboard_open = false;
                    self.entry = TextEntry::new(&std::mem::take(&mut self.opened_with), MAX_KEY_CHARS);
                }
                Outcome::Changed => self.error = None,
                Outcome::None => {}
            }
            return Go::Stay;
        }
        match input {
            Input::Text(TextInput::Char(_) | TextInput::Backspace) => {
                if self.entry.handle(input) == Outcome::Changed {
                    self.error = None;
                }
            }
            Input::Action(Action::Confirm) => return self.confirm(),
            Input::Action(action) if action.is_direction() => self.move_focus(action),
            Input::Pointer(Pointer::Move { x, y }) => {
                if let Some(focus) = hit(&self.hits, x, y) {
                    self.focus = focus;
                }
            }
            Input::Pointer(Pointer::Click { x, y }) => {
                if let Some(focus) = hit(&self.hits, x, y) {
                    self.focus = focus;
                    return self.confirm();
                }
            }
            _ => {}
        }
        Go::Stay
    }

    fn draw(&mut self, gfx: &mut Gfx<'_>, _model: &Model, ctx: &Ctx, look: Palette) {
        const LINE_H: f32 = 36.0;
        self.kind = ctx.input_kind;
        self.hits = vec![(FIELD, Focus::Field)];
        let has_focus = self.focus == Focus::Field;
        let on = desk::look_of(look, has_focus && self.kind == InputKind::Controller);
        let shown = mask(self.entry.text());
        text_entry::draw_field(gfx, FIELD, on, "Paste or type your key", &shown, has_focus);
        let style = words(26, Weight::SemiBold, look.ink);
        let base = gfx.baseline(FIELD.y + FIELD.h + 14.0, LINE_H, style);
        gfx.text(FIELD.x, base, &self.line(), style, Align::Left);
    }

    fn draw_entry(&mut self, gfx: &mut Gfx<'_>, ctx: &Ctx) {
        self.kind = ctx.input_kind;
        let (line, shown) = (self.line(), Shown::Lcd(self.icon()));
        let typing = Typing {
            title: "SteamGridDB API key",
            shown,
            placeholder: "Paste or type your key",
            masked: true,
            line: &line,
            count: "",
            error: self.error.as_deref(),
        };
        behind::draw_typing(gfx, ctx, &mut self.entry, &typing);
    }

    fn lcd(&self, _: &Model, _: &Ctx) -> Lcd {
        self.icon()
    }

    fn watched(&self) -> Option<(f32, f32)> {
        (self.focus == Focus::Field).then_some((FIELD.x + FIELD.w / 2.0, FIELD.y + FIELD.h / 2.0))
    }

    fn extra(&self) -> Option<(&'static str, bool)> {
        Some(("Skip", self.focus == Focus::Skip))
    }

    fn extra_at(&mut self, r: Rect) {
        self.hits.push((r, Focus::Skip));
    }

    fn hints(&self, _model: &Model) -> Vec<Hint> {
        if self.keyboard_open {
            return TextEntry::hints(self.kind, "Save");
        }
        match self.kind {
            InputKind::Keyboard if self.types_in_place() => vec![Hint::new(&[Action::Paste], "Paste")],
            InputKind::Keyboard => Vec::new(),
            InputKind::Controller => vec![Hint::new(&[Action::Confirm], "Type")],
        }
    }

    fn focused_button(&self) -> Option<Button> {
        match self.focus {
            Focus::Button(b) => Some(b),
            _ => None,
        }
    }

    fn text_input(&self) -> bool {
        self.keyboard_open
    }

    /// The focused field is a text field whatever the player last used, so the first key after a
    /// switch from the controller already types (or erases) instead of acting.
    fn types_in_place(&self) -> bool {
        !self.keyboard_open && self.focus == Focus::Field
    }
}

#[cfg(test)]
mod tests {
    use super::super::Setup;
    use super::super::tests::act;
    use super::*;
    use crate::ui::controls::{ControlEvent, Controls};
    use crate::ui::nav::{Screen, Transition};
    use sdl3::keyboard::Keycode;

    const SECRET: &str = "0123456789abcdef0123456789ab3f9a";

    /// Setup on step 5 (the key step), nothing ticked but NES, so earlier steps pass quickly. The
    /// Games Root and the data dir are beside `config_path`, so they last as long as it does.
    fn on_key(config_path: &std::path::Path) -> (Setup, Ctx) {
        let dir = config_path.parent().unwrap();
        let mut ctx = Ctx::empty();
        ctx.config_path = config_path.to_path_buf();
        // Mesen is already in the data dir, so the Cores step downloads nothing.
        ctx.data_dir = dir.join("data");
        let mesen = crate::cores::installed_path(&ctx.data_dir, &crate::cores::MESEN);
        std::fs::create_dir_all(mesen.parent().unwrap()).unwrap();
        std::fs::write(mesen, b"dummy").unwrap();
        ctx.start_download = Box::new(|_, _| panic!("Mesen is already installed"));
        let mut setup = Setup::new(dir.join("Games"));
        act(&mut setup, &mut ctx, Action::Confirm); // tick NES
        act(&mut setup, &mut ctx, Action::Settings); // -> folders (emulators skipped)
        act(&mut setup, &mut ctx, Action::Confirm); // create folders
        act(&mut setup, &mut ctx, Action::Settings); // -> Cores, all installed
        act(&mut setup, &mut ctx, Action::Confirm); // the focused Continue goes on
        assert_eq!(setup.step(), 5);
        (setup, ctx)
    }

    fn typed(setup: &mut Setup, ctx: &mut Ctx, text: &str) {
        for ch in text.chars() {
            setup.handle(Input::Text(TextInput::Char(ch)), ctx);
        }
    }

    fn secrets_file(path: &std::path::Path) -> std::path::PathBuf {
        config::secrets_path(path)
    }

    #[test]
    fn the_mask_matches_settings() {
        assert_eq!(mask("abcdefgh"), "••••efgh");
        assert_eq!(mask("abcd"), "abcd");
    }

    #[test]
    fn finish_with_a_good_key_writes_secrets_then_the_config() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let (mut setup, mut ctx) = on_key(&path);
        typed(&mut setup, &mut ctx, SECRET);
        assert!(matches!(
            act(&mut setup, &mut ctx, Action::Settings),
            Transition::None
        ));
        let saved = config::load_api_key(&path).unwrap();
        assert_eq!(saved.as_ref().map(config::ApiKey::expose), Some(SECRET));
        assert!(ctx.setup_finished.is_some());
    }

    #[test]
    fn a_bad_key_writes_neither_file_and_the_error_does_not_echo_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let (mut setup, mut ctx) = on_key(&path);
        typed(&mut setup, &mut ctx, "wrongkey-123");
        assert!(matches!(
            act(&mut setup, &mut ctx, Action::Settings),
            Transition::None
        ));
        assert_eq!(setup.step(), 5, "stays");
        assert!(!secrets_file(&path).exists());
        assert!(!path.exists());
        assert_eq!(ctx.setup_finished, None);
        assert_eq!(setup.error.as_deref(), Some(BAD_KEY));
        assert!(!BAD_KEY.contains("wrongkey") && !BAD_KEY.contains("-123"));
    }

    #[test]
    fn skip_writes_the_config_and_no_secrets() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let (mut setup, mut ctx) = on_key(&path);
        typed(&mut setup, &mut ctx, SECRET);
        // Move focus from the field to Skip and confirm it, ignoring the typed key.
        act(&mut setup, &mut ctx, Action::Down);
        act(&mut setup, &mut ctx, Action::Left);
        act(&mut setup, &mut ctx, Action::Confirm);
        assert!(path.exists(), "the Config is written");
        assert!(!secrets_file(&path).exists(), "no key saved");
        assert!(ctx.setup_finished.is_some());
    }

    #[test]
    fn an_empty_field_finishes_like_skip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let (mut setup, mut ctx) = on_key(&path);
        act(&mut setup, &mut ctx, Action::Settings);
        assert!(path.exists());
        assert!(!secrets_file(&path).exists());
    }

    #[test]
    fn paste_works_through_paste_inputs() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let (mut setup, mut ctx) = on_key(&path);
        let pasted = format!("\t {SECRET} \n");
        for input in crate::app::paste_inputs(&pasted) {
            setup.handle(input, &mut ctx);
        }
        act(&mut setup, &mut ctx, Action::Settings);
        let saved = config::load_api_key(&path).unwrap();
        assert_eq!(saved.as_ref().map(config::ApiKey::expose), Some(SECRET));
    }

    /// One thing the player does: a key or gamepad event, or text the keyboard typed (SDL's text
    /// input event).
    enum Ev<'a> {
        Event(ControlEvent),
        Typed(&'a str),
    }

    fn down(key: Keycode) -> Ev<'static> {
        Ev::Event(ControlEvent::KeyDown {
            key,
            repeat: false,
            ctrl: false,
            shift: false,
        })
    }

    fn ctrl(key: Keycode) -> Ev<'static> {
        Ev::Event(ControlEvent::KeyDown {
            key,
            repeat: false,
            ctrl: true,
            shift: false,
        })
    }

    /// Feeds `evs` to `setup` through `controls` as `app::feed` does: each in the text mode Setup
    /// asks for by then, with Paste turned into `clipboard`'s characters.
    fn feed(setup: &mut Setup, ctx: &mut Ctx, controls: &mut Controls, evs: &[Ev<'_>], clipboard: &str) {
        for ev in evs {
            let mut inputs = Vec::new();
            controls.text = setup.text_input();
            match ev {
                Ev::Event(event) => controls.handle(0, *event, &mut inputs),
                Ev::Typed(text) => controls.typed(text, &mut inputs),
            }
            for input in inputs {
                match input {
                    Input::Action(Action::Paste) => {
                        for paste in crate::app::paste_inputs(clipboard) {
                            setup.handle(paste, ctx);
                        }
                    }
                    input => {
                        setup.handle(input, ctx);
                    }
                }
            }
        }
    }

    /// The first keys after the controller was last used are read in the field's text mode too:
    /// the step only learns the new input kind on the next frame, so a Backspace there must erase,
    /// not go back to step 4 and throw the key away.
    #[test]
    fn the_first_keys_after_the_controller_already_type_into_the_field() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let (mut setup, mut ctx) = on_key(&path);
        ctx.input_kind = InputKind::Controller;
        setup.tick(&mut ctx);
        let mut controls = Controls::new(InputKind::Controller);
        let keys = [Ev::Typed("ab"), down(Keycode::Backspace), ctrl(Keycode::V)];
        feed(&mut setup, &mut ctx, &mut controls, &keys, "cd");
        assert_eq!(setup.step(), 5, "Backspace erased instead of going back");
        let finish = [down(Keycode::Return)];
        feed(&mut setup, &mut ctx, &mut controls, &finish, "");
        let saved = config::load_api_key(&path).unwrap();
        assert_eq!(saved.as_ref().map(config::ApiKey::expose), Some("acd"));
    }

    /// Setup on step 5 after a frame in which the player used the keyboard.
    fn on_key_by_keyboard(config_path: &std::path::Path) -> (Setup, Ctx, Controls) {
        let (mut setup, mut ctx) = on_key(config_path);
        ctx.input_kind = InputKind::Keyboard;
        setup.tick(&mut ctx);
        (setup, ctx, Controls::new(InputKind::Keyboard))
    }

    #[test]
    fn the_keyboard_types_and_erases_in_the_field_in_place() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let (mut setup, mut ctx, mut controls) = on_key_by_keyboard(&path);
        assert!(
            setup.text_input(),
            "the focused field is a text field on the keyboard"
        );
        let qef = [
            down(Keycode::Q),
            Ev::Typed("q"),
            down(Keycode::E),
            Ev::Typed("e"),
            down(Keycode::F),
            Ev::Typed("f"),
        ];
        feed(&mut setup, &mut ctx, &mut controls, &qef, "");
        let erase = [
            down(Keycode::Backspace),
            down(Keycode::Backspace),
            down(Keycode::Backspace),
        ];
        feed(&mut setup, &mut ctx, &mut controls, &erase, "");
        assert_eq!(setup.step(), 5, "Backspace erases, and does not go back");
        let rest = [Ev::Typed(SECRET), ctrl(Keycode::Comma)];
        feed(&mut setup, &mut ctx, &mut controls, &rest, "");
        let saved = config::load_api_key(&path).unwrap();
        assert_eq!(
            saved.as_ref().map(config::ApiKey::expose),
            Some(SECRET),
            "Q, E and F typed, and erased"
        );
    }

    #[test]
    fn ctrl_v_pastes_into_the_field_through_controls() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let (mut setup, mut ctx, mut controls) = on_key_by_keyboard(&path);
        let pasted = format!("\t {SECRET} \n");
        let evs = [ctrl(Keycode::V), Ev::Typed("v"), ctrl(Keycode::Comma)];
        feed(&mut setup, &mut ctx, &mut controls, &evs, &pasted);
        let saved = config::load_api_key(&path).unwrap();
        assert_eq!(saved.as_ref().map(config::ApiKey::expose), Some(SECRET));
    }

    #[test]
    fn on_the_keyboard_down_leaves_the_field_and_esc_goes_back() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let (mut setup, mut ctx, mut controls) = on_key_by_keyboard(&path);
        assert_eq!(setup.hints()[0], Hint::new(&[Action::Paste], "Paste"));
        feed(&mut setup, &mut ctx, &mut controls, &[down(Keycode::Down)], "");
        assert!(!setup.text_input(), "on Finish, keys act again");
        assert!(setup.hints().iter().all(|h| h.text != "Paste"));
        feed(&mut setup, &mut ctx, &mut controls, &[down(Keycode::Up)], "");
        assert!(setup.text_input());
        feed(&mut setup, &mut ctx, &mut controls, &[down(Keycode::Escape)], "");
        assert_eq!(setup.step(), 4);
    }

    #[test]
    fn enter_in_the_field_finishes_as_the_hint_says() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let (mut setup, mut ctx, mut controls) = on_key_by_keyboard(&path);
        assert_eq!(
            setup.hints(),
            [
                Hint::new(&[Action::Paste], "Paste"),
                Hint::new(&[Action::Start], "Finish"),
                Hint::new(&[Action::Back], "Back"),
            ],
            "as in mockup 30: Ctrl V Paste, Enter Finish, Esc Back"
        );
        let evs = [Ev::Typed(SECRET), down(Keycode::Return)];
        feed(&mut setup, &mut ctx, &mut controls, &evs, "");
        assert!(path.exists(), "the Config is written");
        assert!(ctx.setup_finished.is_some());
        let saved = config::load_api_key(&path).unwrap();
        assert_eq!(saved.as_ref().map(config::ApiKey::expose), Some(SECRET));
    }

    #[test]
    fn cancel_on_the_on_screen_keyboard_puts_the_old_text_back() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let (mut setup, mut ctx) = on_key(&path);
        typed(&mut setup, &mut ctx, SECRET);
        act(&mut setup, &mut ctx, Action::Confirm);
        assert!(setup.text_input(), "the on-screen keyboard is open");
        typed(&mut setup, &mut ctx, "zz");
        act(&mut setup, &mut ctx, Action::Back);
        let keyboard = TextEntry::hints(InputKind::Controller, "Save");
        assert_ne!(setup.hints(), keyboard, "Cancel closes it");
        assert_eq!(setup.step(), 5);
        act(&mut setup, &mut ctx, Action::Settings);
        let saved = config::load_api_key(&path).unwrap();
        assert_eq!(saved.as_ref().map(config::ApiKey::expose), Some(SECRET));
    }

    #[test]
    fn on_a_controller_plus_finishes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let (mut setup, mut ctx) = on_key(&path);
        let mut controls = Controls::new(InputKind::Controller);
        let (pad, button) = (sdl3::joystick::JoystickId::new(7), sdl3::gamepad::Button::Start);
        let plus = [
            Ev::Event(ControlEvent::PadButtonDown { pad, button }),
            Ev::Event(ControlEvent::PadButtonUp { pad, button }),
        ];
        feed(&mut setup, &mut ctx, &mut controls, &plus, "");
        assert!(path.exists(), "the Config is written");
        assert!(ctx.setup_finished.is_some());
    }

    #[test]
    fn on_a_controller_confirm_on_the_field_opens_the_on_screen_keyboard() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let (mut setup, mut ctx) = on_key(&path);
        let keyboard = TextEntry::hints(InputKind::Controller, "Save");
        assert_ne!(setup.hints(), keyboard, "the on-screen keyboard starts closed");
        act(&mut setup, &mut ctx, Action::Confirm);
        assert!(setup.text_input());
        assert_eq!(setup.hints(), keyboard);
    }
}
