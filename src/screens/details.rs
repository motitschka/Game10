//! A Game's Details Page (FR-DET-1, FR-DET-2): the shark sits at the water's edge next to the Game's
//! cover, and beside them are the Game's record and file, with Play and Options, after
//! `design/panthalassa/32-checker-bay.html`.
//!
//! Options and Y open the Game's Options Menu; once the Game is hidden or gone from its folder, the
//! page leaves.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};

use walkdir::WalkDir;

use super::behind::{self, Behind, Face, Moment, Page, middle_dy, path_lines, playtime};
use super::console_page::new_scene;
use super::home::tilde;
use super::options::OptionsMenu;
use crate::cores;
use crate::ctx::Ctx;
use crate::emulators::{self, Emulator};
use crate::launch;
use crate::library::db::GameRow;
use crate::scene::Seat;
use crate::session::sdl::{local_time, now_local};
use crate::session::states::{Local, SLOTS, StatePaths, days_ago};
use crate::systems::{self, Kind, System};
use crate::ui::anim::Eased;
use crate::ui::bay::{self, NAVY, Palette, STEP, YELLOW, names, words};
use crate::ui::cover::{ellipsize, fit_lines};
use crate::ui::gfx::{Align, Gfx};
use crate::ui::input::{Action, Input, Pointer};
use crate::ui::nav::{Hint, Screen, Transition};
use crate::ui::text::Weight;
use crate::ui::theme::Colour;
use crate::ui::{Rect, hit};

/// Left edge of everything beside the handheld, the room there, and the title's top, on the 1080
/// design.
const X: f32 = 1070.0;
const ROOM: f32 = 780.0;
const TOP: f32 = 155.0;
/// The Display Title's largest size, and the one at which it goes over two lines instead.
const TITLE: u16 = 80;
const TITLE_LEAST: u16 = 60;
const TITLE_LINE: f32 = 1.04;
/// The System's line under it: the space over it, its height and the space under it.
const LINE: [f32; 3] = [12.0, 40.0, 30.0];
/// The buttons' height and widths, the space between them, and how much the chosen one stands out.
const BUTTON_H: f32 = 96.0;
const PLAY_W: f32 = 164.0;
const OPTIONS_W: f32 = 238.0;
const BUTTON_GAP: f32 = 24.0;
const RAISED: f32 = 8.0;
const GROWN: f32 = 0.05;
const BUTTON_TAU: f32 = 0.05;
/// The least space between two columns of facts, and between two rows.
const FACT_GAP: f32 = 44.0;
const ROW_GAP: f32 = 20.0;
/// The space inside the facts' panel, at the sides and at the top and bottom, and the room in it.
const FACTS_PAD: [f32; 2] = [30.0, 24.0];
const FACTS_W: f32 = ROOM - 2.0 * FACTS_PAD[0];
/// The most columns of facts.
const COLUMNS: usize = 4;

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Button {
    Play,
    Options,
}

/// What measuring the Game on disk found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Measured {
    pub bytes: u64,
    /// A folder Game (PS3, PS4, PS5, Wii U), whose size is the sum of its files.
    pub folder: bool,
}

/// The Game's size: measured on a thread, since a folder Game can hold thousands of files (NFR-3).
enum Size {
    Pending(Receiver<Option<Measured>>),
    /// `None` when the Game's file or folder can't be read.
    Known(Option<Measured>),
}

/// Measures the file or folder at `path`; `None` if it isn't there.
pub fn measure(path: &Path) -> Option<Measured> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_dir() {
        return Some(Measured {
            bytes: meta.len(),
            folder: false,
        });
    }
    let bytes = WalkDir::new(path)
        .into_iter()
        .filter_map(|e| e.ok()?.metadata().ok())
        .filter(|m| m.is_file())
        .map(|m| m.len())
        .sum();
    Some(Measured { bytes, folder: true })
}

/// Measures `path` on its own thread; the receiver gets the result.
fn measure_in_background(path: PathBuf) -> Receiver<Option<Measured>> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(measure(&path));
    });
    rx
}

/// A size as "512 KB", "1.36 GB" or "22.4 GB": three significant digits, in units of 1024.
pub fn size_label(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64 / 1024.0;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    let digits = match value {
        v if v < 10.0 => 2,
        v if v < 100.0 => 1,
        _ => 0,
    };
    format!("{value:.digits$} {}", UNITS[unit])
}

/// A date as "3 Oct 2026".
pub fn date_label(date: Local) -> String {
    let month = MONTHS[(date.month.clamp(1, 12) - 1) as usize];
    format!("{} {month} {}", date.day, date.year)
}

/// A day relative to `now`: "Today", "Yesterday", else as [`date_label`].
pub fn day_label(then: Local, now: Local) -> String {
    match days_ago(then, now) {
        0 => "Today".to_owned(),
        1 => "Yesterday".to_owned(),
        _ => date_label(then),
    }
}

/// When a Game was last played, in unix seconds, as a day relative to today, or "Never".
pub fn last_played_label(last_played: Option<i64>) -> String {
    match last_played.map(local) {
        None => "Never".to_owned(),
        Some(then) => match (then, now_local()) {
            (Some(then), Some(now)) => day_label(then, now),
            (Some(then), None) => date_label(then),
            (None, _) => String::new(),
        },
    }
}

/// Unix seconds in local time.
fn local(secs: i64) -> Option<Local> {
    local_time(secs.saturating_mul(1_000_000_000))
}

/// The UTC year of unix seconds, four digits (Howard Hinnant's `civil_from_days`, year only).
fn year_label(secs: i64) -> String {
    let z = secs.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    // Months counted from March: 10 and 11 are January and February of the next year.
    let march_month = (5 * doy + 2) / 153;
    format!("{:04}", era * 400 + yoe + i64::from(march_month >= 10))
}

/// How many of the Game's Save State slots are filled; `None` for an External System's Game,
/// whose Standalone Emulator keeps its own, an Upcoming System's, which nothing plays yet, and
/// one whose Core has no states (Switch's).
fn save_state_count(games_root: &Path, game: &GameRow, system: Option<&System>) -> Option<usize> {
    let system = system?;
    if system.kind != Kind::Embedded || cores::for_system(system).is_some_and(|c| !c.has_states()) {
        return None;
    }
    let paths = StatePaths::new(games_root, &game.system, Path::new(&game.rel_path));
    Some((1..=SLOTS).filter(|&n| paths.slot(n).is_file()).count())
}

/// What runs the Game: Panthalassa itself on a Core, or its Standalone Emulator; nothing yet for an
/// Upcoming System's.
fn runs_on(system: &System) -> Option<(&'static str, String)> {
    match system.kind {
        Kind::Upcoming => Some(("Playable", "Not yet".to_owned())),
        Kind::External => emulators::for_system(system).map(|e| ("Emulator", e.name.to_owned())),
        Kind::Embedded => cores::for_system(system).map(|c| ("Core", c.name.to_owned())),
    }
}

/// How wide the columns are that `facts`, of these widths, stand in, row by row: as many as there is
/// room for.
fn columns(facts: &[f32]) -> Vec<f32> {
    let of = |n: usize| -> Vec<f32> {
        let widest = |c| facts.iter().skip(c).step_by(n).fold(0.0, |a: f32, &w| a.max(w));
        (0..n).map(widest).collect()
    };
    let fits = |c: &Vec<f32>| c.iter().sum::<f32>() + FACT_GAP * (c.len() - 1) as f32 <= FACTS_W;
    let mut tries = (2..=COLUMNS.min(facts.len().max(2))).rev().map(of);
    tries.find(fits).unwrap_or_else(|| of(1))
}

/// A Display Title too long for one line, over as many as show all of it, and its size.
fn title_lines(title: &str, mut measure: impl FnMut(&str, u16) -> f32) -> (Vec<String>, u16) {
    let mut fitted = (Vec::new(), TITLE_LEAST);
    for (size, max) in [(TITLE_LEAST, 2), (52, 2), (44, 3)] {
        fitted = (fit_lines(title, ROOM, max, |s| measure(s, size)), size);
        if !fitted.0.iter().any(|line| line.ends_with('…')) {
            break;
        }
    }
    fitted
}

/// The notice under the buttons when Play is off (FR-CAR-9).
fn missing_line(emulator: &Emulator, system: &System) -> String {
    format!(
        "{} isn't installed, so Play is off. The install command is on the {} Console Page.",
        emulator.name, system.name
    )
}

pub struct DetailsPage {
    game: GameRow,
    /// The scene, and where in it the shark sits.
    behind: Behind,
    seat: Seat,
    system: Option<&'static System>,
    /// The `Ctx::revision` the Game was last read at, so Playtime and last played refresh after
    /// a play, which pops back here.
    revision: u64,
    /// The Game was hidden or left its folder: the page pops on its next tick or input.
    gone: bool,
    last_played: String,
    added: String,
    save_states: Option<usize>,
    /// The Game's file or folder, as "~/Games/…".
    path: String,
    size: Size,
    /// The Standalone Emulator, if it isn't installed: Play is then off (FR-CAR-9).
    missing: Option<&'static Emulator>,
    focus: Button,
    /// How chosen Play and Options look, from 0 to 1.
    chosen: [Eased; 2],
    /// The buttons' top edge as last drawn, on the canvas.
    buttons_y: f32,
    /// The colours it was last drawn in.
    look: Palette,
}

impl DetailsPage {
    /// Opened from somewhere else than the scene of Home and the Systems: in one of its own, on the
    /// Game's System's islet.
    pub fn new(game: GameRow, ctx: &Ctx) -> DetailsPage {
        let system = systems::index_of(&game.system).unwrap_or(0);
        DetailsPage::within(game, ctx, Behind::default(), Seat::System(system))
    }

    /// Opened in the scene `behind`, in which the shark goes to `seat`.
    pub fn within(game: GameRow, ctx: &Ctx, behind: Behind, seat: Seat) -> DetailsPage {
        let size = measure_in_background(ctx.games_root.join(&game.rel_path));
        DetailsPage::with_size(game, ctx, (behind, seat), size)
    }

    /// The page with its size coming from `size`.
    fn with_size(
        game: GameRow,
        ctx: &Ctx,
        (behind, seat): (Behind, Seat),
        size: Receiver<Option<Measured>>,
    ) -> DetailsPage {
        let path = tilde(&ctx.games_root.join(&game.rel_path), dirs::home_dir().as_deref());
        let mut page = DetailsPage {
            system: systems::by_id(&game.system),
            game,
            revision: ctx.revision,
            gone: false,
            last_played: String::new(),
            added: String::new(),
            save_states: None,
            path,
            size: Size::Pending(size),
            missing: None,
            focus: Button::Play,
            chosen: [Eased::new(1.0), Eased::new(0.0)],
            buttons_y: TOP + (TITLE as f32 * TITLE_LINE).round() + LINE.iter().sum::<f32>() + middle_dy(),
            look: Palette::at(0.0),
            behind,
            seat,
        };
        page.load_record(ctx);
        page.sync_missing(ctx);
        if page.focus == Button::Options {
            page.chosen = [Eased::new(0.0), Eased::new(1.0)];
        }
        page
    }

    /// Re-reads the Game if the library changed since, e.g. after it was played.
    fn reload_if_changed(&mut self, ctx: &Ctx) {
        if self.revision == ctx.revision {
            return;
        }
        self.revision = ctx.revision;
        match ctx.library.game(self.game.id) {
            Ok(Some(game)) => self.game = game,
            // Hidden or gone from its folder: the page draws what it last knew until it pops.
            Ok(None) => self.gone = true,
            Err(e) => eprintln!("panthalassa: {e}"),
        }
        self.load_record(ctx);
    }

    fn load_record(&mut self, ctx: &Ctx) {
        self.last_played = last_played_label(self.game.last_played);
        self.added = local(self.game.date_added).map_or_else(String::new, date_label);
        self.save_states = save_state_count(&ctx.games_root, &self.game, self.system);
    }

    /// Re-checks the Standalone Emulator, cheap enough for every call; while it is missing, focus
    /// stays on Options (FR-CAR-9).
    fn sync_missing(&mut self, ctx: &Ctx) {
        self.missing = self.system.and_then(|s| ctx.emulators.missing(s));
        if self.missing.is_some() {
            self.focus = Button::Options;
        }
    }

    fn poll_size(&mut self) {
        if let Size::Pending(rx) = &self.size {
            match rx.try_recv() {
                Ok(measured) => self.size = Size::Known(measured),
                Err(TryRecvError::Disconnected) => self.size = Size::Known(None),
                Err(TryRecvError::Empty) => {}
            }
        }
    }

    /// The facts' labels and values: Save States only for an Embedded System's Game, the release year
    /// only once the Release Date is known (FR-DET-2).
    fn facts(&self) -> Vec<(&'static str, String)> {
        let mut facts = vec![
            ("Playtime", playtime(self.game.playtime_secs)),
            ("Last played", self.last_played.clone()),
        ];
        if let Some(n) = self.save_states {
            facts.push(("Save States", format!("{n} of {SLOTS}")));
        }
        if let Some(date) = self.game.release_date {
            facts.push(("Released", year_label(date)));
        }
        facts.extend(self.system.and_then(runs_on));
        let size = match &self.size {
            Size::Pending(_) => "…".to_owned(),
            Size::Known(None) => "—".to_owned(),
            Size::Known(Some(m)) => size_label(m.bytes),
        };
        facts.push(("Size", size));
        facts.push(("Added", self.added.clone()));
        facts
    }

    /// Where a button is while it isn't chosen.
    fn button(&self, button: Button) -> Rect {
        match button {
            Button::Play => Rect::new(X, self.buttons_y, PLAY_W, BUTTON_H),
            Button::Options => Rect::new(X + PLAY_W + BUTTON_GAP, self.buttons_y, OPTIONS_W, BUTTON_H),
        }
    }

    /// The button under a point; Play only while it is on.
    fn button_at(&self, x: f32, y: f32) -> Option<Button> {
        let buttons = [Button::Play, Button::Options].map(|b| (self.button(b), b));
        hit(&buttons, x, y).filter(|&b| b != Button::Play || self.missing.is_none())
    }

    fn press(&self, button: Button, ctx: &mut Ctx) -> Transition {
        match button {
            Button::Play if self.missing.is_none() => launch::confirm_game(&self.game, ctx),
            Button::Play => Transition::None,
            Button::Options => self.options(ctx),
        }
    }

    fn options(&self, ctx: &Ctx) -> Transition {
        Transition::Push(Box::new(OptionsMenu::new(self.game.clone(), ctx)))
    }

    fn step_scene(&mut self, ctx: &Ctx) -> Moment {
        let (seat, cover) = (self.seat, self.game.id as u64);
        let moment = self.behind.step(
            ctx,
            Page::Details,
            || new_scene(ctx),
            |scene| scene.show_details(seat, cover),
        );
        self.look = moment.look;
        moment
    }

    /// Draws the Display Title from `y` down and returns where it ends.
    fn draw_title(&self, gfx: &mut Gfx<'_>, mut y: f32, look: Palette) -> f32 {
        let title = &self.game.title;
        let w = gfx.measure(title, names(TITLE, look.ink));
        let size = ((TITLE as f32 * ROOM / w).floor() as u16).min(TITLE);
        let (lines, size) = if size >= TITLE_LEAST {
            (vec![title.clone()], size)
        } else {
            title_lines(title, |s, size| gfx.measure(s, names(size, look.ink)))
        };
        let style = names(size, look.ink);
        let line_h = (size as f32 * TITLE_LINE).round();
        for line in lines {
            let base = gfx.baseline(y, line_h, style);
            gfx.text(X, base, &line, style, Align::Left);
            y += line_h;
        }
        y
    }

    /// Draws the System, and whether the Game is a Favorite.
    fn draw_line(&self, gfx: &mut Gfx<'_>, y: f32, look: Palette) {
        let style = words(32, Weight::Bold, look.ink);
        let (cy, base) = (y + LINE[1] / 2.0, gfx.baseline(y, LINE[1], style));
        let mut x = X;
        if let Some(system) = self.system {
            x += bay::swatch(gfx, x, cy, Colour::hex(system.colour), look) + 12.0;
            x += gfx.text(x, base, system.name, style, Align::Left) + 30.0;
        }
        if self.game.favorite {
            // Yellow alone is too pale on the sky.
            star(gfx, x + 15.0, cy, 19.0, look.ink);
            star(gfx, x + 15.0, cy, 12.0, YELLOW);
            gfx.text(x + 40.0, base, "Favorite", style, Align::Left);
        }
    }

    fn draw_button(&mut self, gfx: &mut Gfx<'_>, ctx: &Ctx, button: Button, look: Palette) {
        let (label, is_off) = match button {
            Button::Play => ("Play", self.missing.is_some()),
            Button::Options => ("Options", false),
        };
        let eased = &mut self.chosen[button as usize];
        eased.set(if self.focus == button { 1.0 } else { 0.0 });
        let e = eased.step(ctx.animate, BUTTON_TAU);
        let r = self.button(button);
        let (w, h) = (r.w * (1.0 + GROWN * e), r.h * (1.0 + GROWN * e));
        let r = Rect::new(r.x - (w - r.w) / 2.0, r.y - (h - r.h) / 2.0 - RAISED * e, w, h);
        let ink = if e > 0.5 { NAVY } else { look.ink };
        let fill = look.paper.mix(YELLOW, e);
        let (line, ink) = if is_off {
            (look.soft, look.soft)
        } else {
            (look.ink, ink)
        };
        bay::panel(gfx, r, STEP, line, fill);
        let style = names(if e > 0.5 { 38 } else { 36 }, ink);
        let base = gfx.baseline(r.y, r.h, style);
        gfx.text(r.x + r.w / 2.0, base, label, style, Align::Centre);
    }

    /// Draws the notice of the missing emulator from `y` down, if it is missing, and returns where
    /// the next thing goes.
    fn draw_notice(&self, gfx: &mut Gfx<'_>, y: f32) -> f32 {
        const LINE_H: f32 = 34.0;
        const PAD: (f32, f32) = (26.0, 16.0);
        let (Some(emulator), Some(system)) = (self.missing, self.system) else {
            return y;
        };
        let style = words(26, Weight::SemiBold, NAVY);
        let text = missing_line(emulator, system);
        let lines = fit_lines(&text, ROOM - 2.0 * PAD.0, 2, |s| gfx.measure(s, style));
        let widths = lines.iter().map(|line| gfx.measure(line, style));
        let w = widths.fold(0.0, f32::max) + 2.0 * PAD.0;
        let h = lines.len() as f32 * LINE_H + 2.0 * PAD.1;
        bay::panel(gfx, Rect::new(X, y, w, h), STEP, NAVY, YELLOW);
        for (i, line) in lines.iter().enumerate() {
            let base = gfx.baseline(y + PAD.1 + i as f32 * LINE_H, LINE_H, style);
            gfx.text(X + PAD.0, base, line, style, Align::Left);
        }
        y + h + 30.0
    }

    /// Draws the facts in rows on a panel from `y` down, and the Game's file under them.
    fn draw_facts(&self, gfx: &mut Gfx<'_>, mut y: f32, look: Palette) {
        const LABEL_H: f32 = 29.0;
        const FACT_H: f32 = 37.0;
        const PATH_H: f32 = 34.0;
        let [pad_x, pad_y] = FACTS_PAD;
        let left = X + pad_x;
        let quiet = words(24, Weight::Medium, look.ink);
        let strong = words(30, Weight::Bold, look.ink);
        let facts = self.facts();
        let widths: Vec<f32> = facts
            .iter()
            .map(|(label, fact)| gfx.measure(label, quiet).max(gfx.measure(fact, strong)).ceil())
            .collect();
        let columns = columns(&widths);
        let path_style = words(26, Weight::SemiBold, look.ink);
        let path = path_lines(&self.path, FACTS_W, 2, |s| gfx.measure(s, path_style));
        let rows = facts.len().div_ceil(columns.len()) as f32;
        let h = rows * (LABEL_H + FACT_H + ROW_GAP) + LABEL_H + path.len() as f32 * PATH_H + 2.0 * pad_y;
        bay::panel(gfx, Rect::new(X, y, ROOM, h), STEP, look.ink, look.paper);
        y += pad_y;
        for row in facts.chunks(columns.len()) {
            let mut x = left;
            for ((label, fact), w) in row.iter().zip(&columns) {
                let base = gfx.baseline(y, LABEL_H, quiet);
                gfx.text(x, base, label, quiet, Align::Left);
                let base = gfx.baseline(y + LABEL_H, FACT_H, strong);
                let fact = ellipsize(fact, FACTS_W, |s| gfx.measure(s, strong));
                gfx.text(x, base, &fact, strong, Align::Left);
                x += w + FACT_GAP;
            }
            y += LABEL_H + FACT_H + ROW_GAP;
        }
        let is_folder = matches!(self.size, Size::Known(Some(Measured { folder: true, .. })));
        let base = gfx.baseline(y, LABEL_H, quiet);
        let label = if is_folder { "Folder" } else { "File" };
        gfx.text(left, base, label, quiet, Align::Left);
        y += LABEL_H;
        for line in path {
            let base = gfx.baseline(y, PATH_H, path_style);
            gfx.text(left, base, &line, path_style, Align::Left);
            y += PATH_H;
        }
    }
}

/// A five-pointed star centred on (cx, cy), drawn rather than a text glyph (not every font
/// covers "★").
pub(super) fn star(gfx: &mut Gfx<'_>, cx: f32, cy: f32, r: f32, c: Colour) {
    let point = |i: usize, radius: f32| {
        let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
        (cx + radius * a.cos(), cy + radius * a.sin())
    };
    let inner = r * 0.42;
    let pentagon: Vec<_> = (0..5).map(|i| point(2 * i + 1, inner)).collect();
    gfx.fill_polygon(&pentagon, c);
    for i in 0..5 {
        gfx.fill_polygon(
            &[point(2 * i + 9, inner), point(2 * i, r), point(2 * i + 1, inner)],
            c,
        );
    }
}

impl Screen for DetailsPage {
    fn title(&self) -> &str {
        &self.game.title
    }

    fn handle(&mut self, input: Input, ctx: &mut Ctx) -> Transition {
        self.reload_if_changed(ctx);
        if self.gone {
            return Transition::Pop;
        }
        self.sync_missing(ctx);
        match input {
            Input::Action(Action::Back) => return Transition::Pop,
            Input::Action(Action::Options) | Input::Pointer(Pointer::RightClick { .. }) => {
                return self.options(ctx);
            }
            Input::Action(Action::Left) if self.missing.is_none() => self.focus = Button::Play,
            Input::Action(Action::Right) => self.focus = Button::Options,
            Input::Action(Action::Confirm) => return self.press(self.focus, ctx),
            Input::Pointer(Pointer::Move { x, y }) => {
                if let Some(button) = self.button_at(x, y) {
                    self.focus = button;
                }
            }
            Input::Pointer(Pointer::Click { x, y }) => {
                if let Some(button) = self.button_at(x, y) {
                    self.focus = button;
                    return self.press(button, ctx);
                }
            }
            _ => {}
        }
        Transition::None
    }

    fn tick(&mut self, ctx: &mut Ctx) -> Transition {
        self.reload_if_changed(ctx);
        if self.gone {
            return Transition::Pop;
        }
        self.poll_size();
        Transition::None
    }

    fn busy(&self) -> bool {
        matches!(self.size, Size::Pending(_))
    }

    fn draw(&mut self, gfx: &mut Gfx<'_>, ctx: &Ctx) {
        self.reload_if_changed(ctx);
        self.sync_missing(ctx);
        self.poll_size();
        let Moment {
            frame, look, words, ..
        } = self.step_scene(ctx);
        let cover = self.game.id as u64;
        behind::draw_scene(gfx, ctx, &frame, |c| {
            (c == cover).then_some(Face::Game(&self.game))
        });
        let mut words = words;
        words.dy += middle_dy();
        gfx.with_layer(words, |gfx| {
            let y = self.draw_title(gfx, TOP, look) + LINE[0];
            self.draw_line(gfx, y, look);
            let y = y + LINE[1] + LINE[2];
            self.buttons_y = y;
            // The chosen one lies over the other.
            let other = match self.focus {
                Button::Play => Button::Options,
                Button::Options => Button::Play,
            };
            self.draw_button(gfx, ctx, other, look);
            self.draw_button(gfx, ctx, self.focus, look);
            let y = self.draw_notice(gfx, y + BUTTON_H + 30.0);
            self.draw_facts(gfx, y, look);
        });
        // From here on it is where a click finds it.
        self.buttons_y += middle_dy();
    }

    fn bay(&self) -> Option<Palette> {
        Some(self.look)
    }

    fn hints(&self) -> Vec<Hint> {
        let mut hints = Vec::new();
        if self.focus == Button::Play {
            hints.push(Hint::new(&[Action::Confirm], "Play"));
        }
        hints.push(Hint::new(&[Action::Options], "Options"));
        hints.push(Hint::new(&[Action::Back], "Back"));
        hints
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::emulators::Emulators;
    use crate::library::FoundGame;
    use crate::library::db::SortOrder;
    use std::fs::File;

    fn touch(path: &Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        File::create(path).unwrap();
    }

    /// A temporary Games Root and data dir holding one Game of `system` at `rel_path`.
    fn world(system: &'static str, rel_path: &str) -> (tempfile::TempDir, Ctx, GameRow) {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = Ctx::empty();
        ctx.games_root = dir.path().join("Games");
        ctx.data_dir = dir.path().join("data");
        touch(&ctx.games_root.join(rel_path));
        let found = FoundGame {
            system,
            rel_path: rel_path.into(),
            title: "Zelda".into(),
        };
        ctx.library.sync_system(system, &[found], 0).unwrap();
        let game = ctx.library.system_games(system, SortOrder::AZ).unwrap().remove(0);
        (dir, ctx, game)
    }

    fn act(page: &mut DetailsPage, ctx: &mut Ctx, action: Action) -> Transition {
        page.handle(Input::Action(action), ctx)
    }

    fn stat(page: &DetailsPage, key: &str) -> Option<String> {
        page.facts().into_iter().find(|(k, _)| *k == key).map(|(_, v)| v)
    }

    const PLAY_HINT: Hint = Hint::new(&[Action::Confirm], "Play");

    #[test]
    fn play_on_the_details_page_plays_an_embedded_game_whose_core_is_installed() {
        let (_dir, mut ctx, game) = world("snes", "snes/Zelda.sfc");
        touch(&ctx.data_dir.join("cores/bsnes_libretro.so"));
        let mut page = DetailsPage::new(game.clone(), &ctx);
        assert_eq!(page.focus, Button::Play, "focus starts on Play");
        assert_eq!(page.hints()[0], PLAY_HINT);

        assert!(matches!(
            act(&mut page, &mut ctx, Action::Confirm),
            Transition::None
        ));
        assert_eq!(ctx.play.take().map(|p| p.game.id), Some(game.id));
        assert!(ctx.launch.is_none());
    }

    #[test]
    fn play_on_the_details_page_launches_an_external_game_whose_emulator_is_installed() {
        let (_dir, mut ctx, game) = world("wiiu", "wiiu/Zelda.wua");
        let mut page = DetailsPage::new(game.clone(), &ctx);
        let play = page.button(Button::Play);
        let play = (play.x + 10.0, play.y + 10.0);
        page.handle(Input::Pointer(Pointer::Click { x: play.0, y: play.1 }), &mut ctx);
        assert_eq!(ctx.launch.take().map(|g| g.id), Some(game.id), "a click on Play");
        assert!(ctx.play.is_none());

        assert!(matches!(
            act(&mut page, &mut ctx, Action::Confirm),
            Transition::None
        ));
        assert_eq!(ctx.launch.take().map(|g| g.id), Some(game.id), "Confirm on Play");
    }

    #[test]
    fn options_y_confirm_on_options_or_a_right_click_on_the_details_page_opens_its_options_menu() {
        let (_dir, mut ctx, game) = world("wiiu", "wiiu/Zelda.wua");
        let mut page = DetailsPage::new(game, &ctx);
        let opens = |t: Transition| matches!(t, Transition::Push(m) if m.is_modal() && m.title() == "Zelda");
        assert!(opens(act(&mut page, &mut ctx, Action::Options)), "Y");
        act(&mut page, &mut ctx, Action::Right);
        assert_eq!(page.focus, Button::Options);
        assert!(!page.hints().contains(&PLAY_HINT));
        assert!(
            opens(act(&mut page, &mut ctx, Action::Confirm)),
            "Confirm on Options"
        );
        let options = page.button(Button::Options);
        let at = (options.x + 10.0, options.y + 10.0);
        assert!(opens(page.handle(
            Input::Pointer(Pointer::Click { x: at.0, y: at.1 }),
            &mut ctx
        )));
        assert!(opens(page.handle(
            Input::Pointer(Pointer::RightClick { x: 5.0, y: 5.0 }),
            &mut ctx
        )));
        assert!(ctx.launch.is_none() && ctx.play.is_none());
        act(&mut page, &mut ctx, Action::Left);
        assert_eq!(page.focus, Button::Play);
        assert!(matches!(act(&mut page, &mut ctx, Action::Back), Transition::Pop));
    }

    #[test]
    fn hiding_the_game_from_the_details_pages_options_menu_pops_the_page_too() {
        let (_dir, mut ctx, game) = world("wiiu", "wiiu/Zelda.wua");
        let mut page = DetailsPage::new(game.clone(), &ctx);
        let Transition::Push(mut menu) = act(&mut page, &mut ctx, Action::Options) else {
            panic!("Y should open the Options Menu");
        };
        // Past Choose artwork and Rename to Hide (no Save State to load).
        menu.handle(Input::Action(Action::Down), &mut ctx);
        menu.handle(Input::Action(Action::Down), &mut ctx);
        menu.handle(Input::Action(Action::Down), &mut ctx);
        assert!(matches!(
            menu.handle(Input::Action(Action::Confirm), &mut ctx),
            Transition::Pop
        ));
        assert_eq!(ctx.library.game(game.id).unwrap(), None, "hidden");
        assert!(matches!(page.tick(&mut ctx), Transition::Pop));
    }

    #[test]
    fn the_details_page_leaves_once_its_game_is_hidden_or_gone_from_its_folder() {
        let (_dir, mut ctx, game) = world("wiiu", "wiiu/Zelda.wua");
        let mut page = DetailsPage::new(game.clone(), &ctx);
        assert!(matches!(page.tick(&mut ctx), Transition::None));
        ctx.library.set_hidden(game.id, true).unwrap();
        ctx.revision += 1;
        assert!(matches!(page.tick(&mut ctx), Transition::Pop), "hidden");

        let (_dir, mut ctx, game) = world("wiiu", "wiiu/Zelda.wua");
        let mut page = DetailsPage::new(game, &ctx);
        ctx.library.sync_system("wiiu", &[], 1).unwrap();
        ctx.revision += 1;
        assert!(
            matches!(act(&mut page, &mut ctx, Action::Right), Transition::Pop),
            "gone"
        );
    }

    #[test]
    fn with_its_emulator_missing_the_details_page_starts_on_options_and_play_does_nothing() {
        let (_dir, mut ctx, game) = world("wiiu", "wiiu/Zelda.wua");
        ctx.emulators = Emulators::from_installed(Vec::<String>::new());
        let mut page = DetailsPage::new(game, &ctx);
        assert_eq!(page.focus, Button::Options);
        assert_eq!(
            page.hints(),
            [
                Hint::new(&[Action::Options], "Options"),
                Hint::new(&[Action::Back], "Back")
            ]
        );

        act(&mut page, &mut ctx, Action::Left);
        assert_eq!(page.focus, Button::Options, "Play can't take focus");
        assert!(
            matches!(act(&mut page, &mut ctx, Action::Confirm), Transition::Push(_)),
            "Confirm opens the Options Menu, not Play"
        );
        let play = page.button(Button::Play);
        let play = (play.x + 10.0, play.y + 10.0);
        page.handle(Input::Pointer(Pointer::Move { x: play.0, y: play.1 }), &mut ctx);
        assert_eq!(page.focus, Button::Options, "nor the pointer over it");
        let click = page.handle(Input::Pointer(Pointer::Click { x: play.0, y: play.1 }), &mut ctx);
        assert!(matches!(click, Transition::None));
        assert!(ctx.launch.is_none() && ctx.play.is_none());
        assert_eq!(
            missing_line(page.missing.unwrap(), page.system.unwrap()),
            "Cemu isn't installed, so Play is off. The install command is on the Wii U Console Page."
        );
    }

    #[test]
    fn details_playtime_and_last_played_refresh_when_the_library_changes_after_a_play() {
        let (_dir, mut ctx, game) = world("wiiu", "wiiu/Zelda.wua");
        let mut page = DetailsPage::new(game.clone(), &ctx);
        assert_eq!(stat(&page, "Playtime").as_deref(), Some("None yet"));
        assert_eq!(stat(&page, "Last played").as_deref(), Some("Never"));

        // As `launch::record` does when the Game ends and its screen pops back here.
        ctx.library.record_play(game.id, 1000, 3720).unwrap();
        ctx.revision += 1;
        act(&mut page, &mut ctx, Action::Right);

        assert_eq!(stat(&page, "Playtime").as_deref(), Some("1 h 02 min"));
        assert_ne!(stat(&page, "Last played").as_deref(), Some("Never"));
    }

    #[test]
    fn an_embedded_game_counts_its_filled_save_state_slots_and_an_external_one_has_none() {
        let (_dir, ctx, game) = world("snes", "snes/Zelda.sfc");
        let paths = StatePaths::new(&ctx.games_root, "snes", Path::new(&game.rel_path));
        touch(&paths.slot(1));
        touch(&paths.slot(3));
        let page = DetailsPage::new(game, &ctx);
        let keys: Vec<_> = page.facts().into_iter().map(|(k, _)| k).collect();
        assert_eq!(
            keys,
            ["Playtime", "Last played", "Save States", "Core", "Size", "Added"]
        );
        assert_eq!(stat(&page, "Save States").as_deref(), Some("2 of 3"));

        let (_dir, ctx, game) = world("wiiu", "wiiu/Zelda.wua");
        let page = DetailsPage::new(game, &ctx);
        let keys: Vec<_> = page.facts().into_iter().map(|(k, _)| k).collect();
        assert_eq!(keys, ["Playtime", "Last played", "Emulator", "Size", "Added"]);
    }

    #[test]
    fn the_release_year_shows_once_the_release_date_is_known() {
        let (_dir, ctx, mut game) = world("wiiu", "wiiu/Zelda.wua");
        let page = DetailsPage::new(game.clone(), &ctx);
        let keys: Vec<_> = page.facts().into_iter().map(|(k, _)| k).collect();
        assert_eq!(
            keys,
            ["Playtime", "Last played", "Emulator", "Size", "Added"],
            "no Release Date"
        );

        game.release_date = Some(659145600);
        let page = DetailsPage::new(game, &ctx);
        let keys: Vec<_> = page.facts().into_iter().map(|(k, _)| k).collect();
        assert_eq!(
            keys,
            ["Playtime", "Last played", "Released", "Emulator", "Size", "Added"]
        );
        assert_eq!(stat(&page, "Released").as_deref(), Some("1990"));
    }

    #[test]
    fn the_release_year_is_the_utc_year() {
        assert_eq!(year_label(631151999), "1989", "the last second of 1989");
        assert_eq!(year_label(631152000), "1990", "1 Jan 1990, 00:00 UTC");
        assert_eq!(year_label(951782400), "2000", "29 Feb 2000");
        assert_eq!(year_label(-1), "1969");
    }

    #[test]
    fn deleting_the_save_states_from_the_options_menu_updates_the_count() {
        let (_dir, mut ctx, game) = world("snes", "snes/Zelda.sfc");
        let paths = StatePaths::new(&ctx.games_root, "snes", Path::new(&game.rel_path));
        touch(&paths.slot(1));
        let mut page = DetailsPage::new(game, &ctx);
        assert_eq!(stat(&page, "Save States").as_deref(), Some("1 of 3"));
        let Transition::Push(mut menu) = act(&mut page, &mut ctx, Action::Options) else {
            panic!("Y should open the Options Menu");
        };
        // Past Load save state and Start from power-on to Delete save data, whose first row with
        // anything to delete is Save States.
        for action in [Action::Down, Action::Down, Action::Down, Action::Confirm] {
            menu.handle(Input::Action(action), &mut ctx);
        }
        let Transition::Push(mut confirm) = menu.handle(Input::Action(Action::Confirm), &mut ctx) else {
            panic!("expected a confirmation");
        };
        assert_eq!(confirm.title(), "Delete the Save State?");
        // Delete is focused by default (hold mode): arm, then hold Confirm the full second.
        confirm.tick(&mut ctx);
        ctx.confirm_held = true;
        confirm.tick(&mut ctx);
        ctx.ticks += crate::screens::confirm::HOLD_MS;
        confirm.tick(&mut ctx);
        ctx.confirm_held = false;
        act(&mut page, &mut ctx, Action::Right);
        assert_eq!(stat(&page, "Save States").as_deref(), Some("0 of 3"));
    }

    #[test]
    fn details_input_never_waits_for_the_size_which_shows_once_measured() {
        let (_dir, mut ctx, game) = world("wiiu", "wiiu/Zelda.wua");
        // A measurement that hasn't finished: its sender is still held.
        let (tx, rx) = mpsc::channel();
        let mut page = DetailsPage::with_size(game, &ctx, (Behind::default(), Seat::System(0)), rx);
        assert!(page.busy());
        assert!(matches!(
            act(&mut page, &mut ctx, Action::Right),
            Transition::None
        ));
        assert_eq!(page.focus, Button::Options, "input is handled while measuring");
        page.tick(&mut ctx);
        assert_eq!(stat(&page, "Size").as_deref(), Some("…"));

        tx.send(Some(Measured {
            bytes: 512 * 1024,
            folder: false,
        }))
        .unwrap();
        page.tick(&mut ctx);
        assert!(!page.busy());
        assert_eq!(stat(&page, "Size").as_deref(), Some("512 KB"));
    }

    #[test]
    fn a_size_that_cant_be_measured_shows_a_dash() {
        let (_dir, mut ctx, game) = world("wiiu", "wiiu/Zelda.wua");
        let (tx, rx) = mpsc::channel();
        let mut page = DetailsPage::with_size(game, &ctx, (Behind::default(), Seat::System(0)), rx);
        drop(tx);
        page.tick(&mut ctx);
        assert!(!page.busy());
        assert_eq!(stat(&page, "Size").as_deref(), Some("—"));
    }

    #[test]
    fn a_folder_game_measures_the_sum_of_its_files() {
        let dir = tempfile::tempdir().unwrap();
        let game = dir.path().join("wiiu/Xenoblade");
        fs::create_dir_all(game.join("code")).unwrap();
        fs::write(game.join("code/game.rpx"), [0; 300]).unwrap();
        fs::write(game.join("meta.xml"), [0; 20]).unwrap();
        assert_eq!(
            measure(&game),
            Some(Measured {
                bytes: 320,
                folder: true
            })
        );
        assert_eq!(
            measure(&game.join("meta.xml")),
            Some(Measured {
                bytes: 20,
                folder: false
            })
        );
        assert_eq!(measure(&dir.path().join("gone.iso")), None);
    }

    #[test]
    fn sizes_show_three_significant_digits() {
        assert_eq!(size_label(0), "0 B");
        assert_eq!(size_label(1023), "1023 B");
        assert_eq!(size_label(512 * 1024), "512 KB");
        assert_eq!(size_label(1_460_288_880), "1.36 GB");
        assert_eq!(size_label(24_051_816_858), "22.4 GB");
    }

    fn day(year: i32, month: u32, day: u32) -> Local {
        Local {
            year,
            month,
            day,
            hour: 12,
            minute: 0,
        }
    }

    #[test]
    fn dates_show_today_yesterday_or_the_day() {
        let now = day(2026, 10, 21);
        assert_eq!(day_label(day(2026, 10, 21), now), "Today");
        assert_eq!(day_label(day(2026, 10, 20), now), "Yesterday");
        assert_eq!(day_label(day(2026, 10, 3), now), "3 Oct 2026");
        assert_eq!(day_label(day(2025, 12, 31), day(2026, 1, 1)), "Yesterday");
        assert_eq!(date_label(day(2026, 1, 17)), "17 Jan 2026");
    }

    /// Half as wide as high a character.
    #[test]
    fn a_long_title_gets_smaller_before_it_is_cut() {
        let fit = |title: &str| title_lines(title, |s, size| s.chars().count() as f32 * size as f32 / 2.0);
        let word = "abcdefghi ";
        assert_eq!(fit(&word.repeat(4)).1, 60);
        for (words, size, lines) in [(6, 52, 2), (9, 44, 3)] {
            let (fitted, got) = fit(&word.repeat(words));
            assert_eq!((got, fitted.len()), (size, lines), "{fitted:?}");
            assert_eq!(fitted.join(" "), word.repeat(words).trim_end());
        }
        let (fitted, size) = fit(&word.repeat(30));
        assert_eq!((fitted.len(), size), (3, 44));
        assert!(fitted[2].ends_with('…'));
    }

    #[test]
    fn a_game_says_what_runs_it() {
        let by_id = |id| runs_on(systems::by_id(id).unwrap()).unwrap();
        assert_eq!(by_id("wiiu"), ("Emulator", "Cemu".to_owned()));
        assert_eq!(by_id("gc"), ("Core", "Dolphin".to_owned()));
        assert_eq!(by_id("snes"), ("Core", "bsnes".to_owned()));
        for id in ["switch2", "ps5"] {
            assert_eq!(by_id(id), ("Playable", "Not yet".to_owned()), "{id}");
        }
    }

    #[test]
    fn facts_stand_in_as_many_columns_as_there_is_room_for() {
        assert_eq!(
            columns(&[150.0, 100.0, 90.0, 60.0, 170.0]),
            [170.0, 100.0, 90.0, 60.0]
        );
        assert_eq!(columns(&[300.0, 200.0, 100.0, 200.0]), [300.0, 200.0, 100.0]);
        assert_eq!(columns(&[700.0, 300.0]), [700.0]);
        assert_eq!(columns(&[100.0]), [100.0, 0.0]);
    }

    /// From a grid or the search it is a scene of its own; from Home and a Console Page the shark
    /// goes there in theirs, and back.
    #[test]
    fn the_page_shows_its_game_in_the_scene_it_was_opened_in() {
        let (_dir, mut ctx, game) = world("snes", "snes/Zelda.sfc");
        let shown = |page: &mut DetailsPage, ctx: &Ctx| {
            let frame = page.step_scene(ctx).frame;
            frame.cards.iter().map(|c| c.cover).collect::<Vec<_>>()
        };
        let cover = game.id as u64;
        let mut alone = DetailsPage::new(game.clone(), &ctx);
        assert_eq!(shown(&mut alone, &ctx), [cover]);

        let behind = Behind::default();
        let console = crate::screens::console_page::ConsolePage::new;
        let mut console = console(systems::by_id("snes").unwrap(), behind.clone());
        let Transition::Push(_) = console.handle(Input::Action(Action::Confirm), &mut ctx) else {
            panic!("Confirm should open the Game");
        };
        let system = systems::index_of("snes").unwrap();
        let mut page = DetailsPage::within(game.clone(), &ctx, behind.clone(), Seat::System(system));
        assert_eq!(shown(&mut page, &ctx), [cover]);
        assert_eq!(behind.with(|s| s.system()), Some(system));
        // On Home, whose Shelves this scene hasn't seen yet.
        let mut page = DetailsPage::within(game, &ctx, behind.clone(), Seat::Shelf(1));
        assert_eq!(shown(&mut page, &ctx), [cover]);
        assert_eq!(behind.with(|s| s.shelf()), Some(1));
    }
}
