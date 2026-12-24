//! A small modal with a title, body text and one OK button, over the screen that opened it.

use crate::ctx::Ctx;
use crate::ui::Rect;
use crate::ui::desk;
use crate::ui::gfx::Gfx;
use crate::ui::input::{Action, Input, Pointer};
use crate::ui::nav::{Hint, Screen, Transition};

pub struct Message {
    pub title: String,
    pub body: String,
    /// Where OK was last drawn, for the mouse.
    ok_hit: Option<Rect>,
}

impl Message {
    pub fn new(title: impl Into<String>, body: impl Into<String>) -> Message {
        Message {
            title: title.into(),
            body: body.into(),
            ok_hit: None,
        }
    }
}

impl Screen for Message {
    fn title(&self) -> &str {
        &self.title
    }

    fn is_modal(&self) -> bool {
        true
    }

    fn handle(&mut self, input: Input, _: &mut Ctx) -> Transition {
        match input {
            Input::Action(Action::Confirm | Action::Back) | Input::Pointer(Pointer::Back) => Transition::Pop,
            Input::Pointer(Pointer::Click { x, y }) if self.ok_hit.is_some_and(|r| r.contains(x, y)) => {
                Transition::Pop
            }
            _ => Transition::None,
        }
    }

    fn draw(&mut self, gfx: &mut Gfx<'_>, ctx: &Ctx) {
        let look = ctx.behind.look();
        let room = desk::dialog(gfx, look, ("", &self.title, &self.body), desk::BUTTON_H);
        let at = (room.x, room.y);
        self.ok_hit = Some(desk::button(gfx, at, look, "OK", true));
    }

    fn hints(&self) -> Vec<Hint> {
        vec![Hint::new(&[Action::Confirm], "OK")]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn confirm_back_or_a_click_on_ok_closes_it_and_nothing_else_does() {
        let ctx = &mut Ctx::empty();
        let mut m = Message::new("T", "B");
        for input in [Input::Action(Action::Confirm), Input::Action(Action::Back)] {
            assert!(matches!(m.handle(input, ctx), Transition::Pop));
        }
        let click = Input::Pointer(Pointer::Click { x: 10.0, y: 10.0 });
        assert!(matches!(m.handle(click, ctx), Transition::None), "not drawn yet");
        m.ok_hit = Some(Rect::new(0.0, 0.0, 20.0, 20.0));
        assert!(matches!(m.handle(click, ctx), Transition::Pop));
        assert!(matches!(
            m.handle(Input::Action(Action::NextTab), ctx),
            Transition::None
        ));
    }
}
