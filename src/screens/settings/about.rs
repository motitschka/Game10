//! Settings → About, after `screen_settings_about` in `design/generate_mockups.py`: the version, the
//! license, the paths in use and the credits. Plain text, no rows.

use std::path::Path;

use super::Section;
use crate::ctx::Ctx;
use crate::screens::home::tilde;
use crate::ui::Rect;
use crate::ui::bay::{self, Palette, STEP, names, words};
use crate::ui::cover::ellipsize;
use crate::ui::gfx::{Align, Gfx};
use crate::ui::lcd::{Icon, Lcd};
use crate::ui::text::Weight;

/// `env!("CARGO_PKG_LICENSE")`, worded for the About panel ("Licensed under GPL-3.0-or-later").
pub(crate) fn license_line() -> String {
    format!("Licensed under {}", env!("CARGO_PKG_LICENSE"))
}

pub struct About;

impl Section for About {
    fn name(&self) -> &'static str {
        "About"
    }

    fn lcd(&self, _: &Ctx) -> Lcd {
        Lcd::icon(Icon::Fin, "Panthalassa", env!("CARGO_PKG_VERSION"))
    }

    fn draw_body(&mut self, gfx: &mut Gfx<'_>, ctx: &Ctx, r: Rect, look: Palette) {
        const PAD: (f32, f32) = (44.0, 36.0);
        const TITLE_H: f32 = 52.0;
        const HEAD_H: f32 = 48.0;
        const LINE_H: f32 = 42.0;
        const GAP: f32 = 22.0;
        const LABEL_W: f32 = 190.0;
        let home = dirs::home_dir();
        let path = |p: &Path| tilde(p, home.as_deref());
        let paths = [
            ("Config", path(&ctx.config_path)),
            ("Games Root", path(&ctx.games_root)),
            ("Data folder", path(&ctx.data_dir)),
        ];
        let credits = [
            "Made by redshark, github.com/motitschka",
            "Cores from the libretro buildbot",
            "Switch Core: swigino, Panthalassa's fork of suyu",
            "Artwork from SteamGridDB",
        ];
        let lines = 1 + paths.len() + credits.len();
        let h = 2.0 * PAD.1 + TITLE_H + 2.0 * (GAP + HEAD_H) + lines as f32 * LINE_H;
        bay::panel(gfx, Rect { h, ..r }, STEP, look.ink, look.paper);
        let (x, room) = (r.x + PAD.0, r.w - 2.0 * PAD.0);
        let mut y = r.y + PAD.1;
        let mut line = |gfx: &mut Gfx<'_>, x: f32, height: f32, step: bool, style, text: &str| {
            let base = gfx.baseline(y, height, style);
            let text = ellipsize(text, r.x + PAD.0 + room - x, |s| gfx.measure(s, style));
            gfx.text(x, base, &text, style, Align::Left);
            y += if step { height } else { 0.0 };
        };
        let text = words(26, Weight::Medium, look.ink);
        let bold = words(26, Weight::Bold, look.ink);
        let head = names(32, look.ink);
        let version = format!("Panthalassa {}", env!("CARGO_PKG_VERSION"));
        line(gfx, x, TITLE_H, true, names(40, look.ink), &version);
        line(gfx, x, LINE_H, true, text, &license_line());
        line(gfx, x, GAP, true, text, "");
        line(gfx, x, HEAD_H, true, head, "Folders");
        for (label, path) in &paths {
            line(gfx, x, LINE_H, false, text, label);
            line(gfx, x + LABEL_W, LINE_H, true, bold, path);
        }
        line(gfx, x, GAP, true, text, "");
        line(gfx, x, HEAD_H, true, head, "Credits");
        for credit in credits {
            line(gfx, x, LINE_H, true, text, credit);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_license_line_matches_cargo_toml() {
        assert_eq!(
            license_line(),
            format!("Licensed under {}", env!("CARGO_PKG_LICENSE"))
        );
        assert_eq!(license_line(), "Licensed under GPL-3.0-or-later");
    }
}
