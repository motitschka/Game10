//! What lists, grids and dialogs are made of in the Checker Bay look, after
//! `design/panthalassa/32-checker-bay-screens.js`: a heading and rows at the left, beside the shark;
//! a panel at the right; a dialog in the middle. Everything is on the 1920 wide canvas.

use super::Rect;
use super::bay::{self, MARGIN, NAVY, Palette, STEP, WHITE, YELLOW, names, words};
use super::cover::{ellipsize, fit_lines};
use super::gfx::{Align, Gfx, Layer, TextStyle};
use super::text::Weight;
use super::theme::Colour;
use super::{W, h};

/// The left part of the picture, which the shark leaves free.
pub const LEFT: f32 = MARGIN;
pub const TOP: f32 = 134.0;
pub const WIDTH: f32 = 1130.0;
/// Where what is under a heading and one line begins.
pub const BELOW: f32 = TOP + 150.0;

/// What fills a bar that shows how far something is, and warnings.
pub const RED: Colour = Colour::hex(0xEE2B33);

/// The colours of what is chosen.
pub const CHOSEN: Palette = Palette {
    ink: NAVY,
    paper: YELLOW,
    soft: NAVY,
};

/// The colours of a row, a button or a tile.
pub fn look_of(look: Palette, chosen: bool) -> Palette {
    if chosen { CHOSEN } else { look }
}

/// The lowest that something at the left may reach.
pub fn bottom() -> f32 {
    h() - 30.0
}

/// The top of the hint bar.
pub fn hints_top() -> f32 {
    h() - 88.0
}

/// Draws `text` as a screen's heading, as large as fits `width`; returns where the line under it
/// starts.
pub fn heading(gfx: &mut Gfx<'_>, look: Palette, text: &str, width: f32) -> f32 {
    const SIZE: f32 = 64.0;
    const LINE: f32 = 70.0;
    let w = gfx.measure(text, names(SIZE as u16, look.ink));
    let size = (SIZE * (width / w.max(1.0)).min(1.0)).floor().max(40.0);
    let style = names(size as u16, look.ink);
    let text = ellipsize(text, width, |s| gfx.measure(s, style));
    let y = gfx.baseline(TOP, LINE, style);
    gfx.text(LEFT, y, &text, style, Align::Left);
    TOP + LINE + 6.0
}

/// Draws quieter `text` over at most `max` lines from the top `y` on; returns where the next line
/// would start.
pub fn lines(
    gfx: &mut Gfx<'_>,
    (x, y): (f32, f32),
    width: f32,
    max: usize,
    style: TextStyle,
    text: &str,
) -> f32 {
    let line_h = (style.size as f32 * 1.32).round();
    let mut y = y;
    for paragraph in text.lines() {
        for line in fit_lines(paragraph, width, max, |s| gfx.measure(s, style)) {
            let base = gfx.baseline(y, line_h, style);
            gfx.text(x, base, &line, style, Align::Left);
            y += line_h;
        }
    }
    y
}

/// The line under a heading.
pub const fn lead(look: Palette) -> TextStyle {
    words(28, Weight::SemiBold, look.ink)
}

/// A row, tile or button at `r`; returns the colours of what is on it.
pub fn plate(gfx: &mut Gfx<'_>, r: Rect, look: Palette, chosen: bool) -> Palette {
    let on = look_of(look, chosen);
    // The line round it stays the look's own: light in the evening, but dark round yellow.
    bay::panel(gfx, r, STEP, on.ink, on.paper);
    on
}

/// Draws with `f`, paler unless `is_on`.
pub fn faded(gfx: &mut Gfx<'_>, is_on: bool, f: impl FnOnce(&mut Gfx<'_>)) {
    let opacity = if is_on { 1.0 } else { 0.5 };
    let layer = Layer {
        dx: 0.0,
        dy: 0.0,
        opacity,
    };
    gfx.with_layer(layer, f);
}

pub const ROW_H: f32 = 84.0;
pub const ROW_GAP: f32 = 12.0;
const ROW_PAD: f32 = 30.0;

/// What a row says.
#[derive(Debug, Clone, Copy, Default)]
pub struct Words<'a> {
    pub name: &'a str,
    /// Smaller, under the name; empty for none.
    pub sub: &'a str,
    /// Bold at the right; empty for none.
    pub value: &'a str,
    /// Whether the value warns, in red.
    pub warn: bool,
    /// Whether left and right choose another value.
    pub steps: bool,
    /// Whether choosing it opens something further.
    pub opens: bool,
    /// Over how many lines `sub` may go; 0 is one.
    pub sub_lines: usize,
}

/// The height of one line of a row's `sub`.
pub const SUB_H: f32 = 28.0;

/// Draws a row's words on `r`; returns where its arrows are, if it has them.
pub fn row_words(gfx: &mut Gfx<'_>, r: Rect, on: Palette, row: Words<'_>) -> Option<(Rect, Rect)> {
    const ARROW: f32 = 44.0;
    let mut right = r.x + r.w - ROW_PAD;
    if row.opens {
        arrow(gfx, right - 7.0, r.y + r.h / 2.0, 1.0, on.ink);
        right -= 34.0;
    }
    let mut room = right - r.x - ROW_PAD;
    let style = words(29, Weight::SemiBold, on.ink);
    let value_ink = if row.warn { RED } else { on.ink };
    let mut bold = words(29, Weight::ExtraBold, value_ink);
    let arrows_w = if row.steps { 2.0 * ARROW } else { 0.0 };
    // A long choice is written smaller before the row's name is cut.
    if row.steps && gfx.measure(row.name, style) + gfx.measure(row.value, bold) + arrows_w + 30.0 > room {
        bold = words(22, Weight::ExtraBold, value_ink);
    }
    let mut arrows = None;
    if !row.value.is_empty() {
        let value = ellipsize(row.value, room * 0.62, |s| gfx.measure(s, bold));
        let w = gfx.measure(&value, bold);
        let y = gfx.baseline(r.y, r.h, bold);
        let mut x = right;
        if row.steps {
            let (ax, bx) = (right - ARROW - w - ARROW, right - ARROW);
            let cy = r.y + r.h / 2.0;
            arrow(gfx, ax + ARROW / 2.0, cy, -1.0, on.ink);
            arrow(gfx, bx + ARROW / 2.0, cy, 1.0, on.ink);
            arrows = Some((
                Rect::new(ax, r.y, ARROW, r.h),
                Rect::new(bx, r.y, ARROW + ROW_PAD, r.h),
            ));
            x -= ARROW;
        }
        gfx.text(x, y, &value, bold, Align::Right);
        room -= w + arrows_w + 30.0;
    }
    let name = ellipsize(row.name, room, |s| gfx.measure(s, style));
    let x = r.x + ROW_PAD;
    if row.sub.is_empty() {
        let y = gfx.baseline(r.y, r.h, style);
        gfx.text(x, y, &name, style, Align::Left);
        return arrows;
    }
    let small = words(22, Weight::Medium, on.soft);
    let subs = fit_lines(row.sub, room, row.sub_lines.max(1), |s| gfx.measure(s, small));
    let name_h = 36.0;
    let top = r.y + (r.h - name_h - subs.len() as f32 * SUB_H) / 2.0;
    let y = gfx.baseline(top, name_h, style);
    gfx.text(x, y, &name, style, Align::Left);
    for (i, sub) in subs.iter().enumerate() {
        let y = gfx.baseline(top + name_h + i as f32 * SUB_H, SUB_H, small);
        gfx.text(x, y, sub, small, Align::Left);
    }
    arrows
}

/// A small triangle in steps, pointing left (-1) or right (1).
pub fn arrow(gfx: &mut Gfx<'_>, cx: f32, cy: f32, dir: f32, c: Colour) {
    for (i, half) in [12.0, 8.0, 4.0].into_iter().enumerate() {
        let x = cx + dir * (i as f32 * 5.0 - 5.0);
        gfx.fill_rect(
            Rect::new((x - 2.5).round(), (cy - half).round(), 5.0, 2.0 * half),
            c,
        );
    }
}

/// A tick in fat pixels, `size` wide from (`x`, `cy`).
pub fn tick(gfx: &mut Gfx<'_>, x: f32, cy: f32, size: f32, c: Colour) {
    let p = size / 7.0;
    for (i, up) in [2.0, 1.0, 0.0, 1.0, 2.0, 3.0, 4.0].into_iter().enumerate() {
        let r = Rect::new(x + i as f32 * p, cy + (1.0 - up) * p, p + 0.5, 2.0 * p);
        gfx.fill_rect(r, c);
    }
}

pub const BUTTON_H: f32 = 84.0;
pub const BUTTON_GAP: f32 = 20.0;

pub fn button_w(gfx: &mut Gfx<'_>, label: &str) -> f32 {
    gfx.measure(label, names(31, NAVY)).round() + 2.0 * 38.0
}

/// Draws a row of large buttons from (`x`, `y`) on, with the `chosen`-th in yellow, `part` of the way
/// (0 to 1) filled in red; returns where they are.
pub fn buttons(
    gfx: &mut Gfx<'_>,
    (mut x, y): (f32, f32),
    look: Palette,
    labels: &[&str],
    chosen: usize,
    part: f32,
) -> Vec<Rect> {
    let mut places = Vec::new();
    for (i, label) in labels.iter().enumerate() {
        let r = button(gfx, (x, y), look, label, i == chosen);
        if i == chosen && part > 0.0 {
            let inner = r.inset(STEP);
            gfx.fill_rect(Rect::new(inner.x, inner.y, inner.w * part.min(1.0), inner.h), RED);
            let style = names(31, if part > 0.5 { WHITE } else { NAVY });
            let base = gfx.baseline(r.y, r.h, style);
            gfx.text(r.x + r.w / 2.0, base, label, style, Align::Centre);
        }
        x += r.w + BUTTON_GAP;
        places.push(r);
    }
    places
}

/// Draws a large button with its upper left corner at (`x`, `y`); returns where it is.
pub fn button(gfx: &mut Gfx<'_>, (x, y): (f32, f32), look: Palette, label: &str, chosen: bool) -> Rect {
    let r = Rect::new(x, y, button_w(gfx, label), BUTTON_H);
    let on = plate(gfx, r, look, chosen);
    let style = names(31, on.ink);
    let base = gfx.baseline(r.y, r.h, style);
    gfx.text(r.x + r.w / 2.0, base, label, style, Align::Centre);
    r
}

/// A bar filled `part` of the way (0 to 1).
pub fn bar(gfx: &mut Gfx<'_>, r: Rect, look: Palette, part: f32) {
    bay::panel(gfx, r, 6.0, look.ink, look.paper);
    let inner = r.inset(8.0);
    let w = inner.w * part.clamp(0.0, 1.0);
    if w > 0.0 {
        gfx.fill_rect(Rect::new(inner.x, inner.y, w, inner.h), RED);
    }
}

/// A line along the bottom of what is on a plate at `r`, `part` of the way (0 to 1) across it.
pub fn done(gfx: &mut Gfx<'_>, r: Rect, part: f32) {
    let w = (r.w - 4.0 * STEP) * part.clamp(0.0, 1.0);
    if w > 0.0 {
        gfx.fill_rect(Rect::new(r.x + 2.0 * STEP, r.y + r.h - STEP - 6.0, w, 6.0), RED);
    }
}

/// The dialog in the middle, `h` tall: its panel's place.
pub fn middle(height: f32) -> Rect {
    const WIDE: f32 = 920.0;
    let top = ((h() - height) / 2.0).round();
    Rect::new((W - WIDE) / 2.0, top, WIDE, height)
}

/// Draws `text` on a panel from the top of `r` down, as tall as it needs; returns where it is.
pub fn note(gfx: &mut Gfx<'_>, r: Rect, look: Palette, text: &str) -> Rect {
    const PAD: (f32, f32) = (34.0, 26.0);
    const LINE_H: f32 = 40.0;
    let style = words(28, Weight::Medium, look.ink);
    let lines = gfx.wrap(text, style, r.w - 2.0 * PAD.0);
    let r = Rect {
        h: 2.0 * PAD.1 + lines.len() as f32 * LINE_H,
        ..r
    };
    bay::panel(gfx, r, STEP, look.ink, look.paper);
    for (i, line) in lines.iter().enumerate() {
        let base = gfx.baseline(r.y + PAD.1 + i as f32 * LINE_H, LINE_H, style);
        gfx.text(r.x + PAD.0, base, line, style, Align::Left);
    }
    r
}

/// Draws the dialog in the middle with an optional small line at its top, a title, a text under it,
/// and `below` of space, which it returns.
pub fn dialog(gfx: &mut Gfx<'_>, look: Palette, (lead, title, body): (&str, &str, &str), below: f32) -> Rect {
    const PAD: (f32, f32) = (50.0, 44.0);
    const LEAD_H: f32 = 36.0;
    const TITLE_H: f32 = 60.0;
    const BODY_H: f32 = 40.0;
    let room = middle(0.0).w - 2.0 * PAD.0;
    let big = names(54, look.ink);
    let text = words(29, Weight::Medium, look.ink);
    let title = fit_lines(title, room, 3, |s| gfx.measure(s, big));
    let body = if body.is_empty() {
        Vec::new()
    } else {
        gfx.wrap(body, text, room)
    };
    let lead_h = if lead.is_empty() { 0.0 } else { LEAD_H };
    let words_h = lead_h + title.len() as f32 * TITLE_H + 14.0 + body.len() as f32 * BODY_H;
    let gap = if below > 0.0 { 30.0 } else { 0.0 };
    let p = middle(2.0 * PAD.1 + words_h + gap + below);
    bay::panel(gfx, p, STEP, look.ink, look.paper);
    let (x, mut y) = (p.x + PAD.0, p.y + PAD.1);
    if !lead.is_empty() {
        let style = words(26, Weight::SemiBold, look.soft);
        let base = gfx.baseline(y, LEAD_H, style);
        gfx.text(x, base, lead, style, Align::Left);
        y += LEAD_H;
    }
    for line in title {
        let base = gfx.baseline(y, TITLE_H, big);
        gfx.text(x, base, &line, big, Align::Left);
        y += TITLE_H;
    }
    y += 14.0;
    for line in body {
        let base = gfx.baseline(y, BODY_H, text);
        gfx.text(x, base, &line, text, Align::Left);
        y += BODY_H;
    }
    Rect::new(x, y + gap, room, below)
}

/// A Save State slot's picture: 16:9.
pub fn slot_h(w: f32) -> f32 {
    2.0 * SLOT_PAD + ((w - 2.0 * SLOT_PAD) * 9.0 / 16.0).round() + SLOT_WORDS
}

const SLOT_PAD: f32 = 12.0;
const SLOT_WORDS: f32 = 74.0;

/// Draws the `n`-th Save State slot at `r`, [`slot_h`] tall: the image set for `image`, if it has one,
/// over the slot's name and `line`. Without either picture or state, `empty` is written in its place.
pub fn slot(
    gfx: &mut Gfx<'_>,
    r: Rect,
    look: Palette,
    chosen: bool,
    n: usize,
    (image, empty, line): (Option<&str>, &str, &str),
) {
    let on = plate(gfx, r, look, chosen);
    let pic = Rect::new(
        r.x + SLOT_PAD,
        r.y + SLOT_PAD,
        r.w - 2.0 * SLOT_PAD,
        r.h - 2.0 * SLOT_PAD - SLOT_WORDS,
    );
    if !image.is_some_and(|key| gfx.draw_image(key, pic)) {
        gfx.fill_rect(pic, on.ink.mix(on.paper, 0.86));
        let style = words(24, Weight::SemiBold, on.ink);
        let base = gfx.baseline(pic.y, pic.h, style);
        gfx.text(pic.x + pic.w / 2.0, base, empty, style, Align::Centre);
    }
    let y = pic.y + pic.h + 8.0;
    let style = words(25, Weight::Bold, on.ink);
    let base = gfx.baseline(y, 34.0, style);
    gfx.text(pic.x + 4.0, base, &format!("Slot {n}"), style, Align::Left);
    let style = words(21, Weight::Medium, on.ink);
    let line = ellipsize(line, pic.w - 8.0, |s| gfx.measure(s, style));
    let base = gfx.baseline(y + 34.0, 28.0, style);
    gfx.text(pic.x + 4.0, base, &line, style, Align::Left);
}

/// The panel at the right, `height` tall. `at_desk`: over a list, beside the shark, rather than over
/// what is at the right.
pub fn side(height: f32, at_desk: bool) -> Rect {
    let x = if at_desk { 510.0 } else { 1170.0 };
    Rect::new(x, 126.0, 690.0, height)
}

/// A System's name on its colour, on a cover at (`x`, `y`) with `room` for it.
pub fn tag(gfx: &mut Gfx<'_>, (x, y): (f32, f32), room: f32, text: &str, colour: Colour) {
    const H: f32 = 28.0;
    let style = words(18, Weight::Bold, WHITE);
    let text = ellipsize(text, room - 16.0, |s| gfx.measure(s, style));
    let r = Rect::new(x, y, gfx.measure(&text, style).round() + 16.0, H);
    gfx.fill_rect(r, colour.mix(NAVY, 0.34));
    let base = gfx.baseline(r.y, H, style);
    gfx.text(r.x + 8.0, base, &text, style, Align::Left);
}
