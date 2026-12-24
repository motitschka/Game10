//! What the shark's handheld shows beside a list: a picture in 40 x 60 fat pixels about whatever is
//! chosen there, after `LCD` in `design/panthalassa/32-checker-bay-screens.js`.

use std::sync::atomic::{AtomicU64, Ordering};

use super::Rect;
use super::bay::{NAVY, WHITE, names};
use super::chrome;
use super::gfx::{Align, Gfx, Pixels};
use super::input::{Action, ButtonStyle, InputKind, glyph_label};
use super::theme::Colour;
use crate::cores::ScreenLayout;

/// Behind its pictures.
pub const GREEN: Colour = Colour::hex(0xB7F03C);
const RED: Colour = Colour::hex(0xEE2B33);
const SKY: Colour = Colour::hex(0x22C3EE);

/// The picture's size, and that of a fat pixel in it.
const SIZE: (u32, u32) = (600, 900);
const PIXEL: f32 = 15.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Folder,
    Key,
    Chip,
    Lens,
    Tick,
    Bin,
    Clock,
    Fin,
    Heart,
}

impl Icon {
    /// Its rows: `#` in ink, `r` red, `c` blue.
    fn rows(self) -> &'static [&'static str] {
        match self {
            Icon::Folder => &[
                ".#####.........",
                "#######........",
                "###############",
                "#.............#",
                "#.............#",
                "#.............#",
                "#.............#",
                "#.............#",
                "#.............#",
                "###############",
            ],
            Icon::Key => &[
                "..####...........",
                ".######..........",
                "##....##.........",
                "##....###########",
                "##....###########",
                "##....##...##.##.",
                ".######....##.##.",
                "..####...........",
            ],
            Icon::Chip => &[
                "..#..#..#..#..",
                "..#..#..#..#..",
                "##############",
                ".#..........#.",
                ".#..........#.",
                "##.########.##",
                ".#.########.#.",
                ".#.########.#.",
                "##.########.##",
                ".#..........#.",
                ".#..........#.",
                "##############",
                "..#..#..#..#..",
                "..#..#..#..#..",
            ],
            Icon::Lens => &[
                "..#####.....",
                ".##...##....",
                "##.....##...",
                "#.......#...",
                "#.......#...",
                "##.....##...",
                ".##...##....",
                "..#######...",
                ".......###..",
                "........###.",
                ".........###",
                "..........##",
            ],
            Icon::Tick => &[
                "...........##",
                "..........###",
                ".........###.",
                "##......###..",
                "###....###...",
                ".###..###....",
                "..######.....",
                "...####......",
                "....##.......",
            ],
            Icon::Bin => &[
                "....####....",
                "############",
                "............",
                ".##########.",
                ".#.#..#..#..",
                ".#.#..#..#..",
                ".#.#..#..#..",
                ".#.#..#..#..",
                ".#.#..#..#..",
                ".##########.",
            ],
            Icon::Clock => &[
                "...######...",
                "..#......#..",
                ".#...##...#.",
                "#....##....#",
                "#....##....#",
                "#....#####.#",
                "#..........#",
                "#..........#",
                ".#........#.",
                "..#......#..",
                "...######...",
            ],
            Icon::Fin => &[
                "........rr....",
                "......rrrr....",
                "....rrrrrr....",
                "...rrrrrrr....",
                "..rrrrrrrrr...",
                ".rrrrrrrrrr...",
                "rrrrrrrrrrrr..",
                "rrrrrrrrrrrrr.",
                "cccccccccccccc",
                ".cc..ccc..cc..",
                "cccccccccccccc",
            ],
            Icon::Heart => &[
                ".###...###.",
                "#####.#####",
                "###########",
                "###########",
                ".#########.",
                "..#######..",
                "...#####...",
                "....###....",
                ".....#.....",
            ],
        }
    }
}

const SUN: &[&str] = &[
    "......#......",
    ".#....#....#.",
    "..#.......#..",
    "....#####....",
    "...#######...",
    "...#######...",
    "##.#######.##",
    "...#######...",
    "...#######...",
    "....#####....",
    "..#.......#..",
    ".#....#....#.",
    "......#......",
];
const MOON: &[&str] = &[
    "....####....",
    "..####......",
    ".####.......",
    ".###........",
    "####........",
    "####........",
    "####........",
    ".###........",
    ".####.....#.",
    "..########..",
    "....####....",
];

/// The parts of a controller that light up, and their places on the picture.
const PAD: [(f32, f32, f32, f32, PadPart); 10] = [
    (5.0, 12.0, 9.0, 2.0, PadPart::L1),
    (26.0, 12.0, 9.0, 2.0, PadPart::R1),
    (9.0, 17.0, 4.0, 4.0, PadPart::Up),
    (9.0, 25.0, 4.0, 4.0, PadPart::Down),
    (5.0, 21.0, 4.0, 4.0, PadPart::Left),
    (13.0, 21.0, 4.0, 4.0, PadPart::Right),
    (27.0, 17.0, 4.0, 4.0, PadPart::North),
    (27.0, 25.0, 4.0, 4.0, PadPart::South),
    (23.0, 21.0, 4.0, 4.0, PadPart::West),
    (31.0, 21.0, 4.0, 4.0, PadPart::East),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PadPart {
    L1,
    R1,
    Up,
    Down,
    Left,
    Right,
    North,
    South,
    West,
    East,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Lcd {
    /// An icon over a large line, and a small one that may be empty.
    Icon(Icon, String, String),
    /// Whether it is evening.
    Light(bool),
    /// How a two-screen System shows its screens; `tall` when its upper one is much the larger.
    Screens {
        layout: ScreenLayout,
        tall: bool,
    },
    /// This many Games in a row of a grid.
    PerRow(usize),
    Buttons(ButtonStyle),
    /// Home's Shelves: which of them show, and the chosen one.
    Shelves(Vec<bool>, usize),
    /// A System's name and colour, and whether it is ticked.
    System(&'static str, u32, bool),
    /// How much of what is being downloaded is there, in per cent, and what it is.
    Load(u8, String),
    /// The button of a controller that is pressed, and its name.
    Pad(Option<PadPart>, String),
    Paused(Paused),
}

/// A Game that waits, in its last picture.
#[derive(Clone)]
pub struct Paused {
    /// Tells it from every other one.
    id: u64,
    title: String,
    /// The picture's width to its height.
    aspect: f32,
    /// Its picture is still on its way to the handheld's screen, or back.
    is_away: bool,
}

impl Paused {
    /// The image that it draws, set with [`Gfx::set_image`].
    pub const IMAGE: &str = "paused-game";

    pub fn new(title: &str, aspect: f32) -> Paused {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        Paused {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            title: title.to_owned(),
            aspect: aspect.max(0.1),
            is_away: false,
        }
    }

    /// The same Game with its picture on its way.
    pub fn away(&self) -> Paused {
        Paused {
            is_away: true,
            ..self.clone()
        }
    }

    /// Where its picture is on the handheld's screen, in fractions of that.
    pub fn place(&self) -> Rect {
        let (w, h) = (SIZE.0 as f32, SIZE.1 as f32);
        let r = self.picture();
        Rect::new(r.x / w, r.y / h, r.w / w, r.h / h)
    }

    fn picture(&self) -> Rect {
        const TOP: f32 = 200.0;
        const HIGHEST: f32 = 450.0;
        let widest = SIZE.0 as f32;
        let (w, h) = (
            widest.min(HIGHEST * self.aspect),
            HIGHEST.min(widest / self.aspect),
        );
        Rect::new((widest - w) / 2.0, TOP + (HIGHEST - h) / 2.0, w, h)
    }
}

impl PartialEq for Paused {
    fn eq(&self, other: &Paused) -> bool {
        (self.id, self.is_away) == (other.id, other.is_away)
    }
}

impl std::fmt::Debug for Paused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let away = if self.is_away { " away" } else { "" };
        write!(f, "Paused {}{away}", self.id)
    }
}

impl Lcd {
    pub fn icon(icon: Icon, large: impl Into<String>, small: impl Into<String>) -> Lcd {
        Lcd::Icon(icon, large.into(), small.into())
    }

    /// Whether it shows the same as `other`, only further on: more of a download, say.
    pub fn goes_on_from(&self, other: &Lcd) -> bool {
        match (self, other) {
            (Lcd::Load(_, a), Lcd::Load(_, b)) | (Lcd::Pad(_, a), Lcd::Pad(_, b)) => a == b,
            _ => self == other,
        }
    }

    /// Paints it.
    pub fn paint(&self, gfx: &mut Gfx<'_>, ground: Colour) -> Pixels {
        let painted = gfx.paint(SIZE.0, SIZE.1, |gfx| {
            block(gfx, 0.0, 0.0, 40.0, 60.0, ground);
            self.draw(gfx);
        });
        painted.unwrap_or_else(|e| {
            eprintln!("panthalassa: can't draw the handheld's screen: {e}");
            ((1, 1), vec![ground.r, ground.g, ground.b, 255])
        })
    }

    fn draw(&self, gfx: &mut Gfx<'_>) {
        match self {
            Lcd::Icon(icon, large, small) => {
                art(gfx, icon.rows(), 10.0, 2.0, NAVY);
                let y = say(gfx, large, 640.0, 78.0, NAVY);
                say(gfx, small, y + 6.0, 52.0, NAVY);
            }
            Lcd::Light(evening) => {
                art(gfx, if *evening { MOON } else { SUN }, 11.0, 2.4, NAVY);
                let word = if *evening { "Evening" } else { "Day" };
                say(gfx, word, 760.0, 84.0, NAVY);
            }
            Lcd::Screens { layout, tall } => {
                draw_screens(gfx, *layout, *tall);
                say(gfx, layout.label(), 800.0, 62.0, NAVY);
            }
            Lcd::PerRow(n) => {
                let w = 36.0 / *n as f32;
                for i in 0..n * 3 {
                    let (col, row) = ((i % n) as f32, (i / n) as f32);
                    let c = if i == 1 { RED } else { NAVY };
                    let y = 8.0 + row * (w * 1.5 + 0.6);
                    block(gfx, 2.0 + col * w, y, w - 0.8, w * 1.5 - 0.4, c);
                }
                say(gfx, &format!("{n} in a row"), 800.0, 70.0, NAVY);
            }
            Lcd::Buttons(style) => draw_buttons(gfx, *style),
            Lcd::Shelves(shown, chosen) => {
                let pitch = (52.0 / shown.len().max(1) as f32).min(13.0);
                for (i, &on) in shown.iter().enumerate() {
                    let y = 6.0 + i as f32 * pitch;
                    let c = if i == *chosen { RED } else { NAVY };
                    for k in 0..if on { 4 } else { 0 } {
                        block(gfx, 4.0 + k as f32 * 8.4, y, 6.6, pitch - 4.0, c);
                    }
                    block(gfx, 3.0, y + pitch - 3.4, 34.0, 1.0, c);
                }
            }
            Lcd::System(name, colour, ticked) => {
                block(gfx, 0.0, 0.0, 40.0, 26.0, Colour::hex(*colour));
                for i in (0..20).filter(|i| (i + i / 10) % 2 == 1) {
                    let (col, row) = ((i % 10) as f32, (i / 10) as f32);
                    block(gfx, col * 4.0, 18.0 + row * 4.0, 4.0, 4.0, WHITE);
                }
                say(gfx, name, 520.0, 76.0, NAVY);
                if *ticked {
                    art(gfx, Icon::Tick.rows(), 44.0, 1.4, RED);
                }
            }
            Lcd::Load(percent, what) => {
                art(gfx, Icon::Chip.rows(), 7.0, 2.0, NAVY);
                block(gfx, 4.0, 42.0, 32.0, 5.0, NAVY);
                block(gfx, 5.0, 43.0, 30.0, 3.0, WHITE);
                let part = f32::from((*percent).min(100)) / 100.0;
                block(gfx, 5.0, 43.0, 30.0 * part, 3.0, RED);
                say(gfx, &format!("{percent} %"), 800.0, 84.0, NAVY);
                say(gfx, what, 78.0, 50.0, NAVY);
            }
            Lcd::Pad(pressed, name) => {
                block(gfx, 3.0, 14.0, 34.0, 22.0, WHITE);
                block(gfx, 9.0, 21.0, 4.0, 4.0, NAVY);
                for (x, y, w, h, part) in PAD {
                    let c = if *pressed == Some(part) { RED } else { NAVY };
                    block(gfx, x, y, w, h, c);
                }
                let name = if name.is_empty() { "Press a button" } else { name };
                say(gfx, name, 700.0, 80.0, NAVY);
            }
            Lcd::Paused(game) => {
                block(gfx, 0.0, 0.0, 40.0, 60.0, NAVY);
                say(gfx, "Paused", 150.0, 96.0, GREEN);
                if !game.is_away {
                    gfx.draw_image(Paused::IMAGE, game.picture());
                }
                say(gfx, &game.title, 730.0, 58.0, WHITE);
            }
        }
    }
}

/// `w` x `h` fat pixels at (`x`, `y`).
fn block(gfx: &mut Gfx<'_>, x: f32, y: f32, w: f32, h: f32, c: Colour) {
    let r = Rect::new(x * PIXEL, y * PIXEL, w * PIXEL, h * PIXEL);
    gfx.fill_rect(r, c);
}

/// `rows` in the middle of the picture from `y` on, each of their pixels `size` fat ones.
fn art(gfx: &mut Gfx<'_>, rows: &[&str], y: f32, size: f32, ink: Colour) {
    let w = rows.iter().map(|r| r.len()).max().unwrap_or(0) as f32;
    let x = ((40.0 - w * size) / 2.0).round();
    for (j, row) in rows.iter().enumerate() {
        for (i, ch) in row.chars().enumerate() {
            let c = match ch {
                '#' => ink,
                'r' => RED,
                'c' => SKY,
                _ => continue,
            };
            block(gfx, x + i as f32 * size, y + j as f32 * size, size, size, c);
        }
    }
}

/// `text` in the middle, its first line's letters on `y`: over as many lines as it needs, and smaller
/// when a word is too long. Returns where the next line would be.
fn say(gfx: &mut Gfx<'_>, text: &str, y: f32, size: f32, c: Colour) -> f32 {
    const ROOM: f32 = 520.0;
    let style = names(size as u16, c);
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(line) if gfx.measure(&format!("{line} {word}"), style) < ROOM => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    let widest = lines.iter().map(|l| gfx.measure(l, style)).fold(1.0, f32::max);
    let size = (size * (ROOM / widest).min(1.0)).floor();
    let style = names(size as u16, c);
    for (i, line) in lines.iter().enumerate() {
        let y = y + i as f32 * size * 1.06;
        gfx.text(SIZE.0 as f32 / 2.0, y, line, style, Align::Centre);
    }
    y + lines.len() as f32 * size * 1.06
}

fn draw_screens(gfx: &mut Gfx<'_>, layout: ScreenLayout, tall: bool) {
    let mut screen = |x, y, w, h, c| {
        block(gfx, x, y, w, h, NAVY);
        block(gfx, x + 1.0, y + 1.0, w - 2.0, h - 2.0, c);
    };
    match layout {
        ScreenLayout::SideBySide => {
            screen(3.0, 17.0, 16.0, 13.0, WHITE);
            screen(21.0, 17.0, 16.0, 13.0, SKY);
        }
        ScreenLayout::OneScreen => screen(4.0, 13.0, 32.0, 24.0, WHITE),
        ScreenLayout::LargeAndSmall => {
            let (h, y) = if tall { (21.0, 35.0) } else { (25.0, 39.0) };
            screen(3.0, 12.0, 34.0, h, WHITE);
            screen(23.0, y, 14.0, 11.0, SKY);
        }
    }
}

/// The four buttons at the right of a controller in `style`, the one that confirms in red.
fn draw_buttons(gfx: &mut Gfx<'_>, style: ButtonStyle) {
    // Nintendo's confirms at the right and goes back at the bottom, the others the other way round.
    let (right, bottom) = match style {
        ButtonStyle::Nintendo => (Action::Confirm, Action::Back),
        ButtonStyle::Xbox | ButtonStyle::PlayStation => (Action::Back, Action::Confirm),
    };
    let spots = [
        (Action::Sort, 20.0, 13.0),
        (right, 31.0, 24.0),
        (bottom, 20.0, 35.0),
        (Action::Options, 9.0, 24.0),
    ];
    for (action, x, y) in spots {
        let label = glyph_label(action, InputKind::Controller, style);
        let c = if action == Action::Confirm { RED } else { NAVY };
        block(gfx, x - 5.0, y - 4.0, 10.0, 8.0, c);
        block(gfx, x - 4.0, y - 5.0, 8.0, 10.0, c);
        let (cx, cy) = (x * PIXEL, y * PIXEL);
        if chrome::is_symbol(label) {
            chrome::symbol(gfx, cx, cy, 64.0, label, WHITE, c);
        } else {
            gfx.text(cx, cy + 36.0, label, names(100, WHITE), Align::Centre);
        }
    }
    say(gfx, "Red confirms", 800.0, 62.0, NAVY);
}
