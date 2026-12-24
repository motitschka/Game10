//! The Carousel (FR-CAR-2 to FR-CAR-7): every System in System Order, each with an islet of its own
//! in a ring in the sea, after `design/panthalassa/32-checker-bay.html`. The shark stands on the
//! chosen one's.

use super::behind::{self, Behind, Jolt, Moment, Page, middle_dy};
use super::console_page::{ConsolePage, count_label, grid, new_scene};
use crate::ctx::Ctx;
use crate::library::db::Library;
use crate::scene::{Frame, Scene, way_round as way};
use crate::systems::{self, SYSTEMS, System};
use crate::ui::anim::Eased;
use crate::ui::bay::{self, NAVY, Palette, STEP, YELLOW, names, words};
use crate::ui::gfx::{Align, Gfx};
use crate::ui::input::{Action, Input, Pointer};
use crate::ui::nav::{Hint, Screen, Transition};
use crate::ui::scroll::Notches;
use crate::ui::text::Weight;
use crate::ui::theme::Colour;
use crate::ui::{Rect, W, hit};

/// The chosen System's name and the line under it: their tops on the 1080 design and heights.
const NAME: (f32, f32) = (140.0, 100.0);
const LINE: (f32, f32) = (250.0, 43.0);
/// The notice of a missing Standalone Emulator, under the line.
const NOTICE: (f32, f32) = (314.0, 56.0);

/// The bar with a square for every System, on the 1080 design.
const MAP: Rect = Rect::new((W - 1120.0) / 2.0, 926.0, 1120.0, 64.0);
const MAP_PAD: f32 = 24.0;
/// The space a square is clicked in, the square, and how much larger and higher the chosen one is.
const CELL: f32 = 42.0;
const SQUARE: f32 = 24.0;
const GROWN: f32 = 0.7;
const RAISED: f32 = 12.0;
/// How fast a square grows.
const SQUARE_TAU: f32 = 0.06;
/// How much of its colour the square of a System without Games has (FR-CAR-4).
const PALE: f32 = 0.35;

/// While a direction is held, at least this many milliseconds pass from one System to the next: the
/// shark flies past all of them in a second and a half, and their names can still be read.
const HELD_MS: u64 = 80;

/// The System `steps` away from `index` in System Order, wrapping around both ends (FR-CAR-7).
fn wrap(index: usize, steps: i32) -> usize {
    (index as i32 + steps).rem_euclid(SYSTEMS.len() as i32) as usize
}

/// Where the square of the `i`-th System is clicked.
fn cell(i: usize) -> Rect {
    let step = (MAP.w - 2.0 * MAP_PAD - CELL) / (SYSTEMS.len() - 1) as f32;
    let x = MAP.x + MAP_PAD + i as f32 * step;
    Rect::new(x, MAP.y + middle_dy(), CELL, MAP.h)
}

/// The chosen System's index in System Order, from the System stored as last viewed: NES on the
/// first launch, and when the stored one can't be read (FR-CAR-6).
fn restore(library: &Library) -> usize {
    library
        .last_system()
        .map_err(|e| eprintln!("panthalassa: can't read the last System: {e}"))
        .ok()
        .and_then(systems::index_of)
        .unwrap_or(0)
}

/// The line under the chosen System's name.
fn about(system: &System, games: usize) -> String {
    let (maker, year) = (system.maker.name(), system.year);
    format!("{maker}, {year}. {}.", count_label(games))
}

pub struct Carousel {
    behind: Behind,
    /// The chosen System.
    focus: usize,
    /// Game counts in System Order, and the library revision they were read at.
    counts: [usize; SYSTEMS.len()],
    counted: Option<u64>,
    /// The index last written as the last-viewed System (FR-CAR-6).
    saved: usize,
    /// The wheel's `dy` turned into whole Systems: a touchpad sends many small ones (FR-CAR-2).
    notches: Notches,
    jolt: Jolt,
    /// When the last step came, in milliseconds.
    stepped: u64,
    /// How chosen each System's square looks, from 0 to 1.
    chosen: [Eased; SYSTEMS.len()],
    hits: Vec<(Rect, usize)>,
}

impl Carousel {
    /// Opens on the System last viewed (FR-CAR-6), in the scene `behind`.
    pub fn new(library: &Library, behind: Behind) -> Carousel {
        let focus = restore(library);
        Carousel {
            behind,
            focus,
            counts: [0; SYSTEMS.len()],
            counted: None,
            saved: focus,
            notches: Notches::default(),
            jolt: Jolt::REST,
            stepped: 0,
            chosen: std::array::from_fn(|i| Eased::new(if i == focus { 1.0 } else { 0.0 })),
            hits: Vec::new(),
        }
    }

    fn system(&self) -> &'static System {
        &SYSTEMS[self.focus]
    }

    /// Moves the focus `steps` Systems right (left when negative) (FR-CAR-7). Doesn't save: while
    /// a direction is held, this runs many times a second, and saving the chosen System is deferred
    /// to `save` (FR-CAR-6).
    fn step(&mut self, steps: i32) {
        if steps != 0 {
            self.focus = wrap(self.focus, steps);
            self.jolt = Jolt::from(steps.signum(), 0);
        }
    }

    /// One System on in the direction that is pressed or held.
    fn go(&mut self, by: i32, ctx: &Ctx) {
        if !ctx.repeat {
            self.step(by);
        } else if ctx.ticks.saturating_sub(self.stepped) >= HELD_MS {
            self.step(by);
            // The name would only shake.
            self.jolt = Jolt::REST;
        } else {
            return;
        }
        self.stepped = ctx.ticks;
    }

    /// Writes the chosen System as the last viewed, if it isn't already saved (FR-CAR-6).
    fn save(&mut self, ctx: &Ctx) {
        if self.saved == self.focus {
            return;
        }
        self.saved = self.focus;
        if let Err(e) = ctx.library.set_last_system(self.system().id) {
            eprintln!("panthalassa: can't save the last System: {e}");
        }
    }

    fn open(&mut self, ctx: &Ctx) -> Transition {
        self.save(ctx);
        let page = ConsolePage::new(self.system(), self.behind.clone());
        Transition::Push(Box::new(page))
    }

    /// Re-reads the Game counts when the library changed.
    fn refresh(&mut self, ctx: &Ctx) {
        if self.counted == Some(ctx.revision) {
            return;
        }
        match ctx.library.system_counts() {
            Ok(counts) => {
                for (count, system) in self.counts.iter_mut().zip(&SYSTEMS) {
                    *count = counts.get(system.id).copied().unwrap_or(0);
                }
                self.counted = Some(ctx.revision);
            }
            Err(e) => eprintln!("panthalassa: can't count the Games: {e}"),
        }
    }

    /// Moves the scene on to now and to the chosen System, which is saved once the shark has landed
    /// there rather than on every step while a direction is held (FR-CAR-6).
    fn step_scene(&mut self, ctx: &Ctx) -> Moment {
        self.refresh(ctx);
        let (focus, empty) = (self.focus, self.counts.map(|n| n == 0));
        let moment = self.behind.step(
            ctx,
            Page::Systems,
            || new_scene(ctx),
            |scene| {
                scene.set_empty(empty);
                scene.show_systems(focus);
            },
        );
        self.jolt.step(ctx, moment.dt);
        if self.behind.with(|scene| scene.is_moving()) == Some(false) {
            self.save(ctx);
        }
        self.hits = Self::places(&moment.frame);
        moment
    }

    /// Where the Systems are clicked: their squares, and the islets close by, the chosen one first.
    fn places(frame: &Frame) -> Vec<(Rect, usize)> {
        let squares = (0..SYSTEMS.len()).map(|i| (cell(i), i));
        let mut near = frame.near.clone();
        near.sort_by_key(|n| n.by.abs());
        let islets = near.iter().map(|n| (behind::around(frame, n.middle), n.system));
        squares.chain(islets).collect()
    }

    fn draw_head(&self, gfx: &mut Gfx<'_>, ctx: &Ctx, look: Palette) {
        let system = self.system();
        let left = bay::MARGIN;
        let style = names(100, look.ink);
        let base = gfx.baseline(NAME.0, NAME.1, style);
        gfx.text(left, base, system.name, style, Align::Left);
        let style = words(34, Weight::SemiBold, look.ink);
        let base = gfx.baseline(LINE.0, LINE.1, style);
        let line = about(system, self.counts[self.focus]);
        gfx.text(left, base, &line, style, Align::Left);
        if let Some(emulator) = ctx.emulators.missing(system) {
            let style = words(28, Weight::SemiBold, NAVY);
            let text = format!("{} not installed", emulator.name);
            let w = gfx.measure(&text, style) + 44.0;
            let r = Rect::new(left, NOTICE.0, w, NOTICE.1);
            bay::panel(gfx, r, STEP, NAVY, YELLOW);
            let base = gfx.baseline(r.y, r.h, style);
            gfx.text(r.x + 22.0, base, &text, style, Align::Left);
        }
    }

    /// Draws the names of the islets left and right of the chosen one, on yellow with a warning where
    /// the emulator is missing (FR-CAR-9).
    fn draw_tags(gfx: &mut Gfx<'_>, ctx: &Ctx, frame: &Frame, look: Palette) {
        const H: f32 = 40.0;
        for near in frame.near.iter().filter(|n| n.by != 0) {
            let system = &SYSTEMS[near.system];
            let missing = ctx.emulators.missing(system).is_some();
            let (line, fill, text) = if missing {
                (NAVY, YELLOW, format!("! {}", system.name))
            } else {
                (look.ink, look.paper, system.name.to_owned())
            };
            let style = words(24, Weight::SemiBold, line);
            let [x, y, _] = frame.spot(near.front, crate::ui::h());
            let w = gfx.measure(&text, style) + 34.0;
            let r = Rect::new(x - w / 2.0, y + 26.0, w, H);
            // Only whole ones.
            if r.x < 0.0 || r.x + r.w > W {
                continue;
            }
            bay::panel(gfx, r, 4.0, line, fill);
            let base = gfx.baseline(r.y, r.h, style);
            gfx.text(x, base, &text, style, Align::Centre);
        }
    }

    /// Draws a square for every System in its colour, the chosen one raised.
    fn draw_map(&mut self, gfx: &mut Gfx<'_>, ctx: &Ctx, look: Palette) {
        let r = Rect::new(MAP.x, MAP.y + middle_dy(), MAP.w, MAP.h);
        bay::panel(gfx, r, STEP, look.ink, look.paper);
        for (i, system) in SYSTEMS.iter().enumerate() {
            let chosen = &mut self.chosen[i];
            chosen.set(if i == self.focus { 1.0 } else { 0.0 });
            let e = chosen.step(ctx.animate, SQUARE_TAU);
            let cell = cell(i);
            let size = SQUARE * (1.0 + GROWN * e);
            let mid = (cell.x + cell.w / 2.0, cell.y + cell.h / 2.0 - RAISED * e);
            let square = Rect::new(mid.0 - size / 2.0, mid.1 - size / 2.0, size, size);
            if e > 0.05 {
                gfx.fill_rect(square.inset(-5.0 * e), look.ink);
            }
            let colour = Colour::hex(system.colour);
            let is_pale = self.counts[i] == 0 && i != self.focus;
            let colour = if is_pale {
                look.paper.mix(colour, PALE)
            } else {
                colour
            };
            gfx.fill_rect(square, colour);
        }
    }
}

impl Screen for Carousel {
    fn title(&self) -> &str {
        "Systems"
    }

    /// A sideways wheel or swipe moves through the Systems as the wheel does, a System a notch:
    /// right to the next one.
    fn side_wheel(&mut self, dx: f32, _x: f32, _y: f32, _ctx: &mut Ctx) {
        let notches = self.notches.turn(dx);
        self.step(notches);
    }

    fn handle(&mut self, input: Input, ctx: &mut Ctx) -> Transition {
        match input {
            Input::Action(Action::Left) => self.go(-1, ctx),
            Input::Action(Action::Right) => self.go(1, ctx),
            Input::Action(Action::Up | Action::Down) if !ctx.repeat => {
                self.behind.with(Scene::stumble);
            }
            Input::Action(Action::Confirm) => return self.open(ctx),
            Input::Action(Action::Sort) => {
                self.save(ctx);
                return Transition::Push(grid(self.system(), ctx));
            }
            Input::Action(Action::Back) => return Transition::Home,
            Input::Pointer(Pointer::Wheel { dy }) => {
                let notches = self.notches.turn(dy);
                self.step(-notches);
            }
            Input::Pointer(Pointer::Click { x, y }) => match hit(&self.hits, x, y) {
                Some(i) if i == self.focus => return self.open(ctx),
                Some(i) => self.step(way(self.focus, i)),
                None => {}
            },
            _ => {}
        }
        Transition::None
    }

    fn draw(&mut self, gfx: &mut Gfx<'_>, ctx: &Ctx) {
        let Moment {
            frame, look, words, ..
        } = self.step_scene(ctx);
        behind::draw_scene(gfx, ctx, &frame, |_| None);
        gfx.with_layer(words, |gfx| {
            Self::draw_tags(gfx, ctx, &frame, look);
            gfx.with_layer(self.jolt.layer(middle_dy()), |gfx| {
                self.draw_head(gfx, ctx, look);
            });
            self.draw_map(gfx, ctx, look);
        });
    }

    /// A jump still in progress when the Carousel's tab is left, or Panthalassa quits, would otherwise
    /// never land, and the last System would be lost.
    fn leave(&mut self, ctx: &Ctx) {
        self.save(ctx);
    }

    fn hints(&self) -> Vec<Hint> {
        vec![
            Hint::new(&[Action::Confirm], "Show Games"),
            Hint::new(&[Action::Sort], "As a grid"),
            Hint::new(&[Action::Back], "Home"),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::FoundGame;
    use crate::ui;

    fn at(id: &str) -> usize {
        systems::index_of(id).unwrap()
    }

    fn carousel(ctx: &Ctx) -> Carousel {
        Carousel::new(&ctx.library, Behind::default())
    }

    fn act(carousel: &mut Carousel, ctx: &mut Ctx, input: Input) -> Transition {
        carousel.handle(input, ctx)
    }

    fn opened(t: Transition) -> Option<String> {
        match t {
            Transition::Push(screen) => Some(screen.title().to_owned()),
            _ => None,
        }
    }

    #[test]
    fn wrap_goes_round_both_ends() {
        assert_eq!(wrap(at("ps5"), 1), at("nes"));
        assert_eq!(wrap(at("nes"), -1), at("ps5"));
        assert_eq!(wrap(at("nes"), 1), at("gb"));
        assert_eq!(wrap(at("nes"), -2), at("ps4"));
        assert_eq!(wrap(at("nes"), SYSTEMS.len() as i32), at("nes"));
    }

    #[test]
    fn the_way_to_a_system_is_the_short_one() {
        assert_eq!(way(at("nes"), at("nes")), 0);
        assert_eq!(way(at("nes"), at("ps5")), -1);
        assert_eq!(way(at("ps5"), at("gb")), 2);
        for (a, b) in (0..SYSTEMS.len()).flat_map(|a| (0..SYSTEMS.len()).map(move |b| (a, b))) {
            assert_eq!(wrap(a, way(a, b)), b);
            assert!(way(a, b).unsigned_abs() as usize <= SYSTEMS.len() / 2);
        }
    }

    #[test]
    fn right_on_ps5_goes_to_nes_and_left_on_nes_goes_to_ps5() {
        let mut ctx = Ctx::empty();
        ctx.library.set_last_system("ps5").unwrap();
        let mut carousel = carousel(&ctx);
        assert_eq!(carousel.system().id, "ps5");
        act(&mut carousel, &mut ctx, Input::Action(Action::Right));
        assert_eq!(carousel.system().id, "nes");
        act(&mut carousel, &mut ctx, Input::Action(Action::Left));
        assert_eq!(carousel.system().id, "ps5");
        for _ in 0..SYSTEMS.len() * 3 {
            act(&mut carousel, &mut ctx, Input::Action(Action::Left));
        }
        assert_eq!(carousel.system().id, "ps5", "whole laps come back to the start");
    }

    #[test]
    fn a_held_direction_goes_on_at_most_every_80_ms() {
        let mut ctx = Ctx::empty();
        let mut carousel = carousel(&ctx);
        act(&mut carousel, &mut ctx, Input::Action(Action::Right));
        ctx.repeat = true;
        for ms in 1..=400 {
            ctx.ticks = ms;
            act(&mut carousel, &mut ctx, Input::Action(Action::Right));
        }
        assert_eq!(carousel.focus, 1 + 5);
        ctx.repeat = false;
        act(&mut carousel, &mut ctx, Input::Action(Action::Right));
        assert_eq!(carousel.focus, 7, "a press always counts");
    }

    #[test]
    fn the_line_says_who_made_it_and_how_many_games_it_has() {
        assert_eq!(about(&SYSTEMS[at("nes")], 0), "Nintendo, 1986. No games.");
        assert_eq!(about(&SYSTEMS[at("psp")], 1), "Sony, 2005. 1 game.");
    }

    /// The scene has the shark on the chosen System's islet, whose neighbours are the ones next to it
    /// in System Order.
    #[test]
    fn the_scene_follows_the_chosen_system() {
        let mut ctx = Ctx::empty();
        let mut carousel = carousel(&ctx);
        let near = |carousel: &mut Carousel, ctx: &Ctx| {
            let frame = carousel.step_scene(ctx).frame;
            frame.near.iter().map(|n| n.system).collect::<Vec<_>>()
        };
        let ids = ["ps4", "ps5", "nes", "gb", "snes"];
        assert_eq!(near(&mut carousel, &ctx), ids.map(at));
        act(&mut carousel, &mut ctx, Input::Action(Action::Left));
        assert_eq!(near(&mut carousel, &ctx)[2], at("ps5"));
    }

    #[test]
    fn clicking_the_chosen_islet_opens_and_another_or_a_square_moves_focus() {
        for h in [1080.0, 1200.0] {
            ui::with_h(h, || {
                let mut ctx = Ctx::empty();
                let mut carousel = carousel(&ctx);
                let click = |x, y| Input::Pointer(Pointer::Click { x, y });
                let mut on = |x: f32, y: f32| {
                    carousel.step_scene(&ctx);
                    let y = y + (h - 1080.0) / 2.0;
                    let title = opened(act(&mut carousel, &mut ctx, click(x, y)));
                    (carousel.system().id, title)
                };
                assert_eq!(on(1500.0, 780.0), ("gb", None), "the islet to the right");
                assert_eq!(on(420.0, 780.0), ("nes", None), "the islet to the left");
                assert_eq!(on(960.0, 500.0), ("nes", Some("NES".to_owned())), "its own");
                assert_eq!(on(960.0, 200.0), ("nes", None), "the sky");
                let last = cell(SYSTEMS.len() - 1);
                let (x, y) = (last.x + 20.0, last.y + 30.0 - (h - 1080.0) / 2.0);
                assert_eq!(on(x, y), ("ps5", None), "a square");
            });
        }
    }

    #[test]
    fn confirm_opens_the_chosen_system_and_the_wheel_moves() {
        let mut ctx = Ctx::empty();
        let mut carousel = carousel(&ctx);
        let wheel = |dy| Input::Pointer(Pointer::Wheel { dy });
        act(&mut carousel, &mut ctx, wheel(-1.0));
        assert_eq!(carousel.system().id, "gb");
        act(&mut carousel, &mut ctx, wheel(1.0));
        act(&mut carousel, &mut ctx, wheel(1.0));
        assert_eq!(carousel.system().id, "ps5");
        let t = act(&mut carousel, &mut ctx, Input::Action(Action::Confirm));
        assert_eq!(opened(t).as_deref(), Some("PlayStation 5"));
        let t = act(&mut carousel, &mut ctx, Input::Action(Action::Sort));
        assert_eq!(opened(t).as_deref(), Some("PlayStation 5"), "its grid");
    }

    #[test]
    fn back_goes_to_home() {
        let mut ctx = Ctx::empty();
        let mut carousel = carousel(&ctx);
        let t = act(&mut carousel, &mut ctx, Input::Action(Action::Back));
        assert!(matches!(t, Transition::Home));
    }

    /// A touchpad swipe sends many small `dy`: the Carousel moves one System per notch's worth
    /// (1.0) of them, not one per event.
    #[test]
    fn twenty_small_wheel_steps_move_the_carousel_two_systems() {
        let mut ctx = Ctx::empty();
        let mut carousel = carousel(&ctx);
        assert_eq!(carousel.system().id, "nes");
        for _ in 0..20 {
            act(
                &mut carousel,
                &mut ctx,
                Input::Pointer(Pointer::Wheel { dy: -0.1 }),
            );
        }
        assert_eq!(carousel.system().id, "snes", "two Systems on from NES");
    }

    /// A sideways wheel or touchpad swipe moves a System per notch, right to the next one.
    #[test]
    fn a_sideways_wheel_moves_the_carousel_one_system_per_notch() {
        let mut ctx = Ctx::empty();
        let mut carousel = carousel(&ctx);
        assert_eq!(carousel.system().id, "nes");
        carousel.side_wheel(1.0, 960.0, 540.0, &mut ctx);
        assert_eq!(carousel.system().id, "gb", "right: the next System");
        for _ in 0..20 {
            carousel.side_wheel(-0.1, 960.0, 540.0, &mut ctx);
        }
        assert_eq!(carousel.system().id, "ps5", "two Systems back from GB");
    }

    #[test]
    fn opens_on_nes_first_then_on_the_system_last_viewed() {
        let mut ctx = Ctx::empty();
        let mut first = carousel(&ctx);
        assert_eq!(first.system().id, "nes");
        act(&mut first, &mut ctx, Input::Action(Action::Left));
        first.step_scene(&ctx);
        let reopened = carousel(&ctx);
        assert_eq!(reopened.system().id, "ps5");
    }

    #[test]
    fn the_last_system_is_saved_once_a_held_direction_settles_not_on_every_step() {
        let mut ctx = Ctx::empty();
        ctx.animate = true;
        let mut carousel = carousel(&ctx);
        carousel.step_scene(&ctx);
        // A direction held down steps several times while the shark is in the air, as it would every
        // ~35 ms while held; none of those steps should write to the database.
        for _ in 0..5 {
            act(&mut carousel, &mut ctx, Input::Action(Action::Right));
            carousel.step_scene(&ctx);
            assert_eq!(
                ctx.library.last_system().unwrap(),
                "nes",
                "still jumping: not there yet"
            );
        }
        assert_ne!(carousel.system().id, "nes");
        // Land (as turning animation off, e.g. for screenshots, does in one step).
        ctx.animate = false;
        act(&mut carousel, &mut ctx, Input::Action(Action::Right));
        carousel.step_scene(&ctx);
        assert_eq!(ctx.library.last_system().unwrap(), carousel.system().id);
    }

    #[test]
    fn leaving_mid_jump_saves_the_chosen_system() {
        let mut ctx = Ctx::empty();
        ctx.animate = true;
        let mut carousel = carousel(&ctx);
        carousel.step_scene(&ctx);
        act(&mut carousel, &mut ctx, Input::Action(Action::Right));
        carousel.step_scene(&ctx);
        assert_eq!(ctx.library.last_system().unwrap(), "nes", "still jumping");
        // The tab is switched, or Panthalassa quits, before the shark lands.
        carousel.leave(&ctx);
        assert_eq!(ctx.library.last_system().unwrap(), "gb");
    }

    #[test]
    fn an_unknown_stored_system_falls_back_to_nes() {
        let ctx = Ctx::empty();
        ctx.library.set_last_system("dreamcast").unwrap();
        assert_eq!(carousel(&ctx).system().id, "nes");
    }

    #[test]
    fn counts_reload_when_the_library_changes() {
        let mut ctx = Ctx::empty();
        let mut carousel = carousel(&ctx);
        carousel.refresh(&ctx);
        assert_eq!(carousel.counts[at("gc")], 0);
        let found = [FoundGame {
            system: "gc",
            rel_path: "gc/Metroid Prime (USA).iso".to_owned(),
            title: "Metroid Prime".to_owned(),
        }];
        ctx.library.sync_system("gc", &found, 0).unwrap();
        carousel.refresh(&ctx);
        assert_eq!(carousel.counts[at("gc")], 0, "same revision, no reload");
        ctx.revision += 1;
        carousel.refresh(&ctx);
        assert_eq!(carousel.counts[at("gc")], 1);
        assert_eq!(carousel.counts[at("nes")], 0);
    }

    /// From a System's Games and from Home, the shark goes to the same world's other places.
    #[test]
    fn home_the_carousel_and_a_console_page_share_one_scene() {
        use crate::screens::Home;
        let mut ctx = Ctx::empty();
        let behind = Behind::default();
        let mut home = Home::new(behind.clone());
        let mut carousel = Carousel::new(&ctx.library, behind.clone());
        home.handle(Input::Pointer(Pointer::Move { x: 0.0, y: 0.0 }), &mut ctx);
        carousel.step_scene(&ctx);
        ctx.animate = true;
        assert_eq!(behind.with(|s| s.is_moving()), Some(false));
        let page = ConsolePage::new(carousel.system(), behind.clone());
        assert_eq!(page.title(), "NES");
        act(&mut carousel, &mut ctx, Input::Action(Action::Right));
        carousel.step_scene(&ctx);
        assert_eq!(behind.with(|s| (s.is_moving(), s.system())), Some((true, 1)));
    }
}
