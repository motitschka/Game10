//! What the top bar shows and where it can be clicked, and the button symbols no font has. They are
//! drawn by [`super::bay`].

use super::Rect;
use super::gfx::Gfx;
use super::input::{ButtonStyle, InputKind};
use super::theme::Colour;

/// The labels [`symbol`] draws as shapes: Adwaita Sans has no ✕ or ≡, and its ○ □ △ don't match
/// them.
pub fn is_symbol(label: &str) -> bool {
    matches!(label, "✕" | "○" | "□" | "△" | "≡")
}

/// Draws a PlayStation face-button symbol or Xbox's menu button ≡ in `ink`, about `size` across and
/// centred on (`cx`, `cy`), over a button filled with `fill`. Draws nothing for other labels.
pub fn symbol(gfx: &mut Gfx<'_>, cx: f32, cy: f32, size: f32, label: &str, ink: Colour, fill: Colour) {
    let stroke = size * 0.18;
    let h = size / 2.0;
    match label {
        "✕" => {
            let d = h * 0.8;
            gfx.line(cx - d, cy - d, cx + d, cy + d, stroke, ink);
            gfx.line(cx - d, cy + d, cx + d, cy - d, stroke, ink);
        }
        "○" => gfx.stroke_circle(cx, cy, h * 0.9, stroke, ink),
        "□" => {
            let d = h * 0.8;
            gfx.stroke_round_rect(Rect::new(cx - d, cy - d, 2.0 * d, 2.0 * d), 1.0, stroke, ink);
        }
        "△" => {
            // An outline as a filled triangle with the button's fill inset by the stroke; centred
            // by its height, so the centroid sits a quarter of the circumradius below the centre.
            let r = h * 1.05;
            let tri = |r: f32| {
                let (cy, sin, cos) = (cy + h * 1.05 / 4.0, 0.866 * r, 0.5 * r);
                [(cx, cy - r), (cx + sin, cy + cos), (cx - sin, cy + cos)]
            };
            gfx.fill_polygon(&tri(r), ink);
            gfx.fill_polygon(&tri(r - 2.0 * stroke), fill);
        }
        "≡" => {
            for dy in [-0.6 * h, 0.0, 0.6 * h] {
                gfx.line(cx - h * 0.8, cy + dy, cx + h * 0.8, cy + dy, stroke, ink);
            }
        }
        _ => {}
    }
}

/// What the top bar shows.
pub struct TopBar<'a> {
    /// Tab labels and the active one, when the screen has tabs.
    pub tabs: Option<(&'a [&'a str], usize)>,
    /// Title of the screen Back returns to, for the "‹ title" affordance.
    pub back: Option<&'a str>,
    /// The time, when the clock shows.
    pub clock: Option<&'a str>,
    /// Whether the search pill shows: only with a library, and not under the Search screen, which
    /// draws its own field there.
    pub search: bool,
    /// Whether the Settings gear shows: only with a library.
    pub settings: bool,
    pub kind: InputKind,
    pub style: ButtonStyle,
    pub pointer: Option<(f32, f32)>,
}

/// Clickable areas of the top bar.
pub struct TopBarHits {
    pub tabs: Vec<(Rect, usize)>,
    pub back: Option<Rect>,
    pub search: Option<Rect>,
    pub settings: Option<Rect>,
}
