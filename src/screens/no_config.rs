//! Shown instead of First-run Setup when the Config exists but can't be read.

use crate::config::ConfigError;
use crate::ctx::Ctx;
use crate::screens::behind::{self, Shown};
use crate::ui::Rect;
use crate::ui::desk;
use crate::ui::gfx::Gfx;
use crate::ui::input::{Action, Input, Pointer};
use crate::ui::lcd::{Icon, Lcd};
use crate::ui::nav::{Hint, Screen, Transition};

pub struct NoConfig {
    heading: &'static str,
    body: String,
}

impl NoConfig {
    pub fn unreadable(error: &ConfigError) -> NoConfig {
        NoConfig {
            heading: "Your Config couldn't be read",
            body: error.to_string(),
        }
    }
}

impl Screen for NoConfig {
    fn title(&self) -> &str {
        "First-run Setup"
    }

    fn handle(&mut self, input: Input, _: &mut Ctx) -> Transition {
        match input {
            Input::Action(Action::Back) | Input::Pointer(Pointer::Back) => Transition::Quit,
            _ => Transition::None,
        }
    }

    fn draw(&mut self, gfx: &mut Gfx<'_>, ctx: &Ctx) {
        let shown = Shown::Lcd(Lcd::icon(Icon::Folder, "Config", ""));
        let moment = ctx
            .behind
            .desk(ctx, &shown, (desk::LEFT + 400.0, desk::TOP + 60.0));
        behind::draw_desk(gfx, ctx, &moment.frame, &shown);
        let look = moment.look;
        gfx.with_layer(moment.words, |gfx| {
            let y = desk::heading(gfx, look, self.heading, desk::WIDTH);
            let r = Rect::new(desk::LEFT, y + 20.0, desk::WIDTH, 0.0);
            desk::note(gfx, r, look, &self.body);
        });
    }

    fn hints(&self) -> Vec<Hint> {
        vec![Hint::new(&[Action::Back], "Quit")]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn back_quits() {
        let error = ConfigError::BadApiKey(std::path::PathBuf::from("/secrets.toml"));
        let mut screen = NoConfig::unreadable(&error);
        assert!(matches!(
            screen.handle(Input::Action(Action::Back), &mut Ctx::empty()),
            Transition::Quit
        ));
        assert!(matches!(
            screen.handle(Input::Pointer(Pointer::Back), &mut Ctx::empty()),
            Transition::Quit
        ));
        assert!(matches!(
            screen.handle(Input::Action(Action::Confirm), &mut Ctx::empty()),
            Transition::None
        ));
    }
}
