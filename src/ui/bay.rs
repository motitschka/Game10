//! The Checker Bay look (ADR 0025): its colours, lettering, panels with stepped pixel corners, top
//! bar and hint bar, after `design/panthalassa/32-checker-bay.html`. What is behind them is in
//! [`crate::scene`].

use super::chrome::{TopBar, TopBarHits};
use super::cover::fit_lines;
use super::gfx::{Align, Gfx, Pixels, TextStyle};
use super::input::{Action, ButtonStyle, InputKind, glyph_label};
use super::nav::Hint;
use super::text::{Family, Weight};
use super::theme::Colour;
use super::{Rect, W};
use crate::artwork::Picture;

pub const WHITE: Colour = Colour::hex(0xFFFFFF);
/// What is chosen: always the same, with dark letters.
pub const YELLOW: Colour = Colour::hex(0xFFE04A);
/// The letters on [`YELLOW`].
pub const NAVY: Colour = Colour::hex(0x0B2350);
/// The fins in the app's name.
const FIN_RED: Colour = Colour::hex(0xE01F2B);

/// The free space at the left and right of the canvas.
pub const MARGIN: f32 = 70.0;

/// The step of a panel's corner, and the width of the line round it.
pub const STEP: f32 = 8.0;
const LINE: f32 = 4.0;

/// The look's colours at an hour.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    /// Letters, lines and key caps.
    pub ink: Colour,
    /// Panels.
    pub paper: Colour,
    /// Quieter letters on panels.
    pub soft: Colour,
}

const DAY: Palette = Palette {
    ink: NAVY,
    paper: WHITE,
    soft: Colour::hex(0x3D5580),
};
const EVENING: Palette = Palette {
    ink: Colour::hex(0xFFF3DC),
    paper: Colour::hex(0x1B2057),
    soft: Colour::hex(0xB9BDF0),
};

impl Palette {
    /// The colours `evening` of the way (0 to 1) from day to evening. Ink and paper trade places in
    /// between, so they change at once halfway rather than meet in the same grey.
    pub fn at(evening: f32) -> Palette {
        if evening < 0.5 { DAY } else { EVENING }
    }
}

/// When it is evening in the menus (Settings → Display).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Daylight {
    /// In the evening and at night by the local clock.
    #[default]
    Clock,
    Day,
    Evening,
}

impl Daylight {
    pub const ALL: [Daylight; 3] = [Daylight::Clock, Daylight::Day, Daylight::Evening];

    /// The name the library's `settings` table stores it under.
    pub fn id(self) -> &'static str {
        match self {
            Daylight::Clock => "clock",
            Daylight::Day => "day",
            Daylight::Evening => "evening",
        }
    }

    pub fn from_id(id: &str) -> Option<Daylight> {
        Daylight::ALL.into_iter().find(|d| d.id() == id)
    }

    /// The label its Settings row shows.
    pub fn label(self) -> &'static str {
        match self {
            Daylight::Clock => "Follow the clock",
            Daylight::Day => "Always day",
            Daylight::Evening => "Always evening",
        }
    }

    /// The choice `by` further in [`Daylight::ALL`], wrapping around.
    pub fn step(self, by: isize) -> Daylight {
        let n = Daylight::ALL.len() as isize;
        let i = Daylight::ALL.iter().position(|&d| d == self).unwrap_or(0) as isize;
        Daylight::ALL[(i + by).rem_euclid(n) as usize]
    }

    /// Whether it is evening at the local `hour` (0 to 23), from 19:00 to 7:00 by the clock; day
    /// when the hour isn't known.
    pub fn is_evening(self, hour: Option<u32>) -> bool {
        match self {
            Daylight::Clock => hour.is_some_and(|h| !(7..19).contains(&h)),
            Daylight::Day => false,
            Daylight::Evening => true,
        }
    }
}

/// Lettering for words.
pub const fn words(size: u16, weight: Weight, colour: Colour) -> TextStyle {
    TextStyle::new(size, weight, colour).family(Family::Gabarito)
}

/// Lettering for names and headings.
pub const fn names(size: u16, colour: Colour) -> TextStyle {
    TextStyle::new(size, Weight::ExtraBold, colour).family(Family::Rounded)
}

/// Fills `r` with corners of two steps of `g` each.
fn stepped(gfx: &mut Gfx<'_>, r: Rect, g: f32, c: Colour) {
    let g = g.min(r.w / 4.0).min(r.h / 4.0);
    for (dx, y, h) in [
        (2.0 * g, 0.0, g),
        (g, g, g),
        (0.0, 2.0 * g, r.h - 4.0 * g),
        (g, r.h - 2.0 * g, g),
        (2.0 * g, r.h - g, g),
    ] {
        gfx.fill_rect(Rect::new(r.x + dx, r.y + y, r.w - 2.0 * dx, h), c);
    }
}

/// A panel with corners in steps of `g`: `fill` inside a `line`.
pub fn panel(gfx: &mut Gfx<'_>, r: Rect, g: f32, line: Colour, fill: Colour) {
    let r = Rect::new(r.x.round(), r.y.round(), r.w.round(), r.h.round());
    stepped(gfx, r, g, line);
    stepped(gfx, r.inset(LINE), g, fill);
}

/// The key cap for `label` with its left edge at `x`, centred on `cy`; returns its width.
pub fn key_cap(gfx: &mut Gfx<'_>, x: f32, cy: f32, label: &str, look: Palette) -> f32 {
    const H: f32 = 36.0;
    let w = key_cap_width(gfx, label);
    let style = words(22, Weight::Bold, look.paper);
    let r = Rect::new(x.round(), (cy - H / 2.0).round(), w, H);
    stepped(gfx, r, 4.0, look.ink);
    let y = gfx.baseline(r.y, H, style);
    gfx.text(r.x + w / 2.0, y, label, style, Align::Centre);
    w
}

pub fn key_cap_width(gfx: &mut Gfx<'_>, label: &str) -> f32 {
    let style = words(22, Weight::Bold, NAVY);
    (gfx.measure(label, style) + 18.0).max(38.0).round()
}

/// The letters of the app's name but A, which is a shark's fin, in pixels.
fn letter(ch: char) -> [&'static str; 7] {
    match ch {
        'P' => ["xxxx.", "xxxxx", "xx.xx", "xxxxx", "xxxx.", "xx...", "xx..."],
        'N' => [
            "xx..xx", "xxx.xx", "xxxxxx", "xxxxxx", "xx.xxx", "xx..xx", "xx..xx",
        ],
        'T' => [
            "xxxxxx", "xxxxxx", "..xx..", "..xx..", "..xx..", "..xx..", "..xx..",
        ],
        'H' => ["xx.xx", "xx.xx", "xxxxx", "xxxxx", "xx.xx", "xx.xx", "xx.xx"],
        'L' => ["xx...", "xx...", "xx...", "xx...", "xx...", "xxxxx", "xxxxx"],
        _ => [".xxxx", "xxxxx", "xx...", "xxxxx", "...xx", "xxxxx", "xxxx."],
    }
}

/// The fin: x to the right and y up from its lower left corner, in the letters' pixels. The first
/// point sees all others.
const FIN: [(f32, f32); 7] = [
    (4.6, 7.0),
    (1.6, 5.2),
    (0.3, 2.6),
    (0.0, 0.0),
    (6.4, 0.0),
    (4.9, 2.2),
    (4.4, 4.6),
];
const FIN_W: f32 = 6.4;
const LETTER_GAP: f32 = 0.8;
const NAME: &str = "PANTHALASSA";

/// Draws the runs of `x` in `rows` as pixels of `size`, the first at (`x`, `y`).
fn pixels(gfx: &mut Gfx<'_>, (x, y): (f32, f32), size: f32, rows: &[&str], c: Colour) {
    for (j, row) in rows.iter().enumerate() {
        let mut from = None;
        for (i, ch) in row.chars().chain(['.']).enumerate() {
            match (ch, from) {
                ('x', None) => from = Some(i),
                ('x', Some(_)) | (_, None) => {}
                (_, Some(first)) => {
                    // A little over the next row, so that no gap shows between them at any scale.
                    let (w, h) = ((i - first) as f32 * size, size + 0.6);
                    let at = (x + first as f32 * size, y + j as f32 * size);
                    gfx.fill_rect(Rect::new(at.0, at.1, w, h), c);
                    from = None;
                }
            }
        }
    }
}

/// The app's name in pixels, `w` wide from (`x`, `y`).
pub fn logo(gfx: &mut Gfx<'_>, x: f32, y: f32, w: f32, ink: Colour) {
    let wide = |ch| match ch {
        'A' => FIN_W,
        ch => letter(ch)[0].len() as f32,
    };
    let whole: f32 = NAME.chars().map(|ch| wide(ch) + LETTER_GAP).sum::<f32>() - LETTER_GAP;
    let size = w / whole;
    let mut x = x;
    for ch in NAME.chars() {
        if ch == 'A' {
            let fin = FIN.map(|(a, up)| (x + a * size, y + (7.0 - up) * size));
            gfx.fill_polygon(&fin, FIN_RED);
        } else {
            pixels(gfx, (x, y), size, &letter(ch), ink);
        }
        x += (wide(ch) + LETTER_GAP) * size;
    }
}

const SEARCH: [&str; 12] = [
    "..xxxxx.....",
    ".xxxxxxx....",
    "xx.....xx...",
    "xx.....xx...",
    "xx.....xx...",
    "xx.....xx...",
    "xx.....xx...",
    ".xxxxxxx....",
    "..xxxxxxx...",
    "........xx..",
    ".........xx.",
    "..........xx",
];
const GEAR: [&str; 12] = [
    ".....xx.....",
    "..xx.xx.xx..",
    ".xxxxxxxxxx.",
    ".xxxxxxxxxx.",
    "..xxx..xxx..",
    "xxxx....xxxx",
    "xxxx....xxxx",
    "..xxx..xxx..",
    ".xxxxxxxxxx.",
    ".xxxxxxxxxx.",
    "..xx.xx.xx..",
    ".....xx.....",
];

/// The middle of the top bar.
const BAR_Y: f32 = 55.0;
const LOGO_W: f32 = 330.0;
/// A round button of the top bar.
const BUTTON: f32 = 62.0;

/// The top bar's button at `r` with `icon` in it, and under it the key that does the same.
fn button(gfx: &mut Gfx<'_>, r: Rect, icon: &[&str; 12], label: &str, hover: bool, look: Palette) {
    let (fill, ink) = if hover {
        (YELLOW, NAVY)
    } else {
        (look.paper, look.ink)
    };
    panel(gfx, r, 6.0, look.ink, fill);
    pixels(gfx, (r.x + 17.0, r.y + 17.0), 28.0 / 12.0, icon, ink);
    const H: f32 = 24.0;
    let style = words(16, Weight::Bold, look.paper);
    let w = (gfx.measure(label, style) + 14.0).max(26.0).round();
    let cap = Rect::new((r.x + (r.w - w) / 2.0).round(), r.y + r.h - 8.0, w, H);
    stepped(gfx, cap, 3.0, look.ink);
    let y = gfx.baseline(cap.y, H, style);
    gfx.text(cap.x + w / 2.0, y, label, style, Align::Centre);
}

/// Draws the top bar: the app's name, the tabs with the buttons that switch them, Search, Settings
/// and the clock.
pub fn topbar(gfx: &mut Gfx<'_>, bar: &TopBar<'_>, look: Palette) -> TopBarHits {
    let hovered = |r: Rect| bar.pointer.is_some_and(|(x, y)| r.contains(x, y));
    let key = |action| glyph_label(action, bar.kind, bar.style);
    logo(gfx, MARGIN, BAR_Y - 24.0, LOGO_W, look.ink);

    let mut tabs = Vec::new();
    if let Some((labels, active)) = bar.tabs {
        const GAP: f32 = 16.0;
        const PAD: f32 = 26.0;
        const H: f32 = 54.0;
        let caps = [Action::PrevTab, Action::NextTab].map(key);
        let style = names(28, look.ink);
        let widths: Vec<f32> = labels
            .iter()
            .map(|l| (gfx.measure(l, style) + 2.0 * PAD).round())
            .collect();
        let caps_w: f32 = caps.iter().map(|c| key_cap_width(gfx, c)).sum();
        let whole = widths.iter().sum::<f32>() + caps_w + GAP * (labels.len() + 1) as f32;
        let mut x = ((W - whole) / 2.0).round();
        x += key_cap(gfx, x, BAR_Y, caps[0], look) + GAP;
        for (i, (label, w)) in labels.iter().zip(widths).enumerate() {
            let r = Rect::new(x, BAR_Y - H / 2.0, w, H);
            if i == active {
                panel(gfx, r, STEP, look.ink, look.paper);
            } else if hovered(r) {
                panel(gfx, r, STEP, look.ink, YELLOW);
            }
            let colour = if i != active && hovered(r) { NAVY } else { look.ink };
            let y = gfx.baseline(r.y, H, style);
            gfx.text(x + PAD, y, label, names(28, colour), Align::Left);
            tabs.push((r, i));
            x += w + GAP;
        }
        key_cap(gfx, x, BAR_Y, caps[1], look);
    }

    let mut x = W - MARGIN;
    if let Some(clock) = bar.clock {
        let style = names(34, look.ink);
        let y = gfx.baseline(BAR_Y - 21.0, 42.0, style);
        // As wide whatever the time, so the buttons stay where they are.
        gfx.text(x, y, clock, style, Align::Right);
        x -= gfx.measure("00:00", style).ceil() + 26.0;
    }
    let mut place = |shown: bool, icon, action| {
        shown.then(|| {
            x -= BUTTON;
            let r = Rect::new(x, BAR_Y - BUTTON / 2.0, BUTTON, BUTTON);
            button(gfx, r, icon, key(action), hovered(r), look);
            x -= 12.0;
            r
        })
    };
    let settings = place(bar.settings, &GEAR, Action::Settings);
    let search = place(bar.search, &SEARCH, Action::Search);
    TopBarHits {
        tabs,
        back: None,
        search,
        settings,
    }
}

/// Draws the hint bar at the lower right; returns where each hint is and what a click on it does.
pub fn hintbar(
    gfx: &mut Gfx<'_>,
    hints: &[Hint],
    kind: InputKind,
    style: ButtonStyle,
    pointer: Option<(f32, f32)>,
    look: Palette,
) -> Vec<(Rect, Action)> {
    const H: f32 = 56.0;
    const PAD: f32 = 24.0;
    const GAP: f32 = 26.0;
    const NEAR: f32 = 9.0;
    if hints.is_empty() {
        return Vec::new();
    }
    let text = words(23, Weight::SemiBold, look.ink);
    let widths: Vec<f32> = hints
        .iter()
        .map(|hint| {
            let caps = hint.actions.iter().map(|&a| glyph_label(a, kind, style));
            let caps: f32 = caps.map(|label| key_cap_width(gfx, label) + NEAR).sum();
            caps + gfx.measure(hint.text, text).round()
        })
        .collect();
    let whole = widths.iter().sum::<f32>() + GAP * (hints.len() - 1) as f32 + 2.0 * PAD;
    let r = Rect::new(W - MARGIN - whole, super::h() - 32.0 - H, whole, H);
    panel(gfx, r, STEP, look.ink, look.paper);
    let mut hits = Vec::new();
    let mut x = r.x + PAD;
    for (hint, w) in hints.iter().zip(widths) {
        let area = Rect::new(x - GAP / 2.0, r.y, w + GAP, H);
        let mut at = x;
        for &action in hint.actions.iter() {
            at += key_cap(gfx, at, r.y + H / 2.0, glyph_label(action, kind, style), look) + NEAR;
        }
        let y = gfx.baseline(r.y, H, text);
        gfx.text(at, y, hint.text, text, Align::Left);
        if let Some(&first) = hint.actions.first() {
            if pointer.is_some_and(|(px, py)| area.contains(px, py)) {
                gfx.fill_rect(Rect::new(at, y + 5.0, x + w - at, 3.0), look.ink);
            }
            hits.push((area, first));
        }
        x += w + GAP;
    }
    hits
}

/// A small square in a System's colour.
pub fn swatch(gfx: &mut Gfx<'_>, x: f32, cy: f32, colour: Colour, look: Palette) -> f32 {
    const SIZE: f32 = 24.0;
    panel(
        gfx,
        Rect::new(x, cy - SIZE / 2.0, SIZE, SIZE),
        3.0,
        look.ink,
        colour,
    );
    SIZE
}

/// The size of the covers drawn for the scene.
const COVER: (u32, u32) = (480, 720);

/// A cover for the scene without a picture of its own (see [`plain_cover`]).
pub fn drawn_cover(gfx: &mut Gfx<'_>, title: &str, tag: &str, colour: Colour) -> Pixels {
    let made = gfx.paint(COVER.0, COVER.1, |gfx| {
        let r = Rect::new(0.0, 0.0, COVER.0 as f32, COVER.1 as f32);
        plain_cover(gfx, r, title, tag, colour);
    });
    made.unwrap_or_else(|e| {
        eprintln!("panthalassa: can't draw a cover: {e}");
        ((1, 1), vec![colour.r, colour.g, colour.b, 255])
    })
}

/// Draws a cover without a picture of its own in `r`: `title` on a label over a checkered floor in
/// `colour`, and `tag` at the top.
pub fn plain_cover(gfx: &mut Gfx<'_>, r: Rect, title: &str, tag: &str, colour: Colour) {
    let k = r.w / COVER.0 as f32;
    let at = |x: f32, y: f32, w: f32, h: f32| Rect::new(r.x + x * k, r.y + y * k, w * k, h * k);
    let (w, h) = (COVER.0 as f32, COVER.1 as f32);
    gfx.fill_rect(r, colour);
    const TILE: f32 = 80.0;
    let light = WHITE.alpha(0.2);
    for row in 0..4 {
        for col in (row % 2..6).step_by(2) {
            let (x, y) = (col as f32 * TILE, h - (row + 1) as f32 * TILE);
            gfx.fill_rect(at(x, y, TILE, TILE), light);
        }
    }
    const PAD: f32 = 36.0;
    const LINE_H: f32 = 58.0;
    let size = |x: f32| (x * k).round().max(11.0) as u16;
    let style = names(size(50.0), NAVY);
    let room = (w - if k < 1.0 { 3.0 } else { 4.0 } * PAD) * k;
    let lines = fit_lines(title, room, 5, |s| gfx.measure(s, style));
    let label = lines.len() as f32 * LINE_H + 2.0 * PAD;
    let top = (h - label) / 2.0;
    panel(
        gfx,
        at(PAD, top, w - 2.0 * PAD, label),
        (10.0 * k).max(3.0),
        NAVY,
        WHITE,
    );
    for (i, line) in lines.iter().enumerate() {
        let line_r = at(0.0, top + PAD + i as f32 * LINE_H, w, LINE_H);
        let y = gfx.baseline(line_r.y, line_r.h, style);
        gfx.text(r.x + r.w / 2.0, y, line, style, Align::Centre);
    }
    if !tag.is_empty() {
        let style = words(size(34.0), Weight::Bold, WHITE);
        let tag_w = gfx.measure(tag, style).round() + 36.0 * k;
        let box_r = Rect::new(r.x + PAD * k, r.y + PAD * k, tag_w, 56.0 * k);
        stepped(gfx, box_r, 6.0 * k, NAVY);
        let y = gfx.baseline(box_r.y, box_r.h, style);
        gfx.text(box_r.x + 18.0 * k, y, tag, style, Align::Left);
    }
}

/// An Artwork picture's pixels.
pub fn picture_cover(picture: &Picture) -> Pixels {
    ((picture.width, picture.height), picture.rgba.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG relative luminance.
    fn luminance(c: Colour) -> f32 {
        let f = |v: u8| {
            let v = v as f32 / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * f(c.r) + 0.7152 * f(c.g) + 0.0722 * f(c.b)
    }

    fn contrast(a: Colour, b: Colour) -> f32 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn letters_on_panels_can_be_read_by_day_and_in_the_evening() {
        for look in [Palette::at(0.0), Palette::at(1.0)] {
            assert!(contrast(look.ink, look.paper) >= 4.5, "{look:?}");
            assert!(contrast(look.soft, look.paper) >= 4.5, "{look:?}");
        }
        assert!(contrast(NAVY, YELLOW) >= 4.5);
    }

    #[test]
    fn the_evening_is_from_19_to_7_or_as_chosen() {
        let clock = |h| Daylight::Clock.is_evening(Some(h));
        assert_eq!(
            [6, 7, 18, 19, 23, 0].map(clock),
            [true, false, false, true, true, true]
        );
        assert!(!Daylight::Clock.is_evening(None));
        assert!(!Daylight::Day.is_evening(Some(22)));
        assert!(Daylight::Evening.is_evening(Some(12)));
        assert_eq!(Daylight::Evening.step(1), Daylight::Clock);
        assert_eq!(Daylight::Clock.step(-1), Daylight::Evening);
    }

    #[test]
    fn every_letter_of_the_name_is_drawn_in_full_rows() {
        for ch in NAME.chars().filter(|&c| c != 'A') {
            let rows = letter(ch);
            assert!(rows.iter().all(|r| r.len() == rows[0].len()), "{ch}");
        }
    }
}
