//! On top while a Standalone Emulator runs (FR-EXT-2): says how to come back, and swallows all
//! input, since the player quits with the emulator's own controls (FR-EXT-3).

use crate::ctx::Ctx;
use crate::emulators::Emulator;
use crate::ui::bay::words;
use crate::ui::desk;
use crate::ui::gfx::{Align, Gfx};
use crate::ui::input::Input;
use crate::ui::nav::{Hint, Screen, Transition};
use crate::ui::text::Weight;

/// What the Playing screen says about `title` running in `emulator`.
pub fn text(title: &str, emulator: &Emulator) -> String {
    let name = emulator.name;
    let mut text =
        format!("{title} is running in {name}. Quit it with {name}'s own controls to come back here.");
    if emulator.stays_open {
        text += &format!("\nWhen you're done, close {name}'s window: Playtime counts until it closes.");
    }
    text
}

pub struct Playing {
    title: String,
    body: String,
    waiting: String,
}

impl Playing {
    pub fn new(title: &str, emulator: &Emulator) -> Playing {
        Playing {
            title: title.to_owned(),
            body: text(title, emulator),
            waiting: format!("Waiting for {}…", emulator.name),
        }
    }
}

impl Screen for Playing {
    fn title(&self) -> &str {
        "Playing"
    }

    fn is_modal(&self) -> bool {
        true
    }

    fn handle(&mut self, _: Input, _: &mut Ctx) -> Transition {
        Transition::None
    }

    fn draw(&mut self, gfx: &mut Gfx<'_>, ctx: &Ctx) {
        const WAITING_H: f32 = 34.0;
        let look = ctx.behind.look();
        let room = desk::dialog(gfx, look, ("Playing", &self.title, &self.body), WAITING_H);
        let style = words(26, Weight::SemiBold, look.soft);
        let base = gfx.baseline(room.y, room.h, style);
        gfx.text(room.x, base, &self.waiting, style, Align::Left);
    }

    fn hints(&self) -> Vec<Hint> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::emulators::{CEMU, SHADPS4};

    #[test]
    fn says_how_to_come_back_and_to_close_emulators_that_stay_open() {
        assert_eq!(
            text("Zelda", &CEMU),
            "Zelda is running in Cemu. Quit it with Cemu's own controls to come back here."
        );
        assert_eq!(
            text("Bloodborne", &SHADPS4),
            "Bloodborne is running in shadPS4. Quit it with shadPS4's own controls to come back here.\n\
             When you're done, close shadPS4's window: Playtime counts until it closes."
        );
    }
}
