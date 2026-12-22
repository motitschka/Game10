//! The Timer Window: a separate, resizable window showing the splits panel during every Run
//! (FR-RUN-9, ADR 0013), after `screen_timer_window` in `design/generate_mockups.py`. It has a
//! renderer of its own; whatever it does leaves the OpenGL context that was current as it was, so
//! neither Panthalassa's renderer nor a Core's context notices it.

use std::ffi::CStr;
use std::mem::ManuallyDrop;
use std::path::Path;
use std::time::{Duration, Instant};

use sdl3::VideoSubsystem;
use sdl3::event::{Event, WindowEvent};
use sdl3::mouse::MouseButton;
use sdl3::rect::{Point, Rect};
use sdl3::render::{TextureCreator, create_renderer};
use sdl3::video::{WindowContext, WindowFlags};

use crate::ctx::Ctx;
use crate::screens::splits_panel;
use crate::session::gl::KeepCurrent;
use crate::speedrun::live::LiveRun;
use crate::ui;
use crate::ui::gfx::Gfx;
use crate::ui::text::Fonts;
use crate::ui::theme::SURFACE;

/// The window's size at first, and how much of the panel, in logical pixels, always fits in it: a
/// smaller window shows it smaller, a bigger one bigger, with more rows or wider ones.
const SIZE: (u32, u32) = (480, 800);
/// The smallest the window gets, where the panel's text can still be read.
const MIN_SIZE: (u32, u32) = (360, 600);
const ROW_H: f32 = 44.0;
/// It shows at most 30 frames a second, as it only shows a time.
pub const INTERVAL: Duration = Duration::from_nanos(1_000_000_000 / 30);

/// Where the window was when it closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    pub size: (u32, u32),
    /// Its position on the desktop; `None` where windows aren't told theirs (Wayland).
    pub at: Option<(i32, i32)>,
}

impl Place {
    /// How the library's `settings` table keeps it: "width height", then "x y" if known.
    pub fn to_setting(self) -> String {
        let (w, h) = self.size;
        match self.at {
            Some((x, y)) => format!("{w} {h} {x} {y}"),
            None => format!("{w} {h}"),
        }
    }

    pub fn from_setting(value: &str) -> Option<Place> {
        let numbers: Result<Vec<i32>, _> = value.split(' ').map(str::parse).collect();
        let (w, h, at) = match numbers.ok()?[..] {
            [w, h] => (w, h, None),
            [w, h, x, y] => (w, h, Some((x, y))),
            _ => return None,
        };
        Some(Place {
            size: (u32::try_from(w).ok()?, u32::try_from(h).ok()?),
            at,
        })
    }

    /// The place to open at with these `displays`: no bigger than they are, and where the desktop
    /// puts it when the middle of its top edge, which it is moved by, is on none of them.
    fn on(self, displays: &[Rect]) -> Place {
        let top = |(x, y)| Point::new(x + self.size.0 as i32 / 2, y);
        let display = |at| displays.iter().find(|d| d.contains_point(top(at)));
        let at = self.at.filter(|&at| display(at).is_some());
        let room = match at.and_then(display) {
            Some(d) => (d.width(), d.height()),
            None => displays
                .iter()
                .fold((0, 0), |(w, h), d| (w.max(d.width()), h.max(d.height()))),
        };
        let fit = |size: u32, room: u32, min: u32| if room > 0 { size.min(room) } else { size }.max(min);
        Place {
            size: (
                fit(self.size.0, room.0, MIN_SIZE.0),
                fit(self.size.1, room.1, MIN_SIZE.1),
            ),
            at,
        }
    }
}

/// The open window. Its `Gfx` borrows `creator`, which only its `Drop` frees.
struct Open {
    gfx: ManuallyDrop<Gfx<'static>>,
    creator: *mut TextureCreator<WindowContext>,
    /// When it shows its next frame.
    due: Instant,
    /// Where it last drew the panel, in logical pixels.
    panel: ui::Rect,
}

impl Open {
    fn new(video: &VideoSubsystem, driver: &CStr, place: Place, now: Instant) -> Result<Open, String> {
        let _gl = KeepCurrent::hold();
        let fonts = Fonts::new()?;
        let mut builder = video.window("Panthalassa Timer", place.size.0, place.size.1);
        builder.resizable().hidden();
        if driver == c"opengl" {
            // Else SDL makes the window again for the renderer.
            builder.opengl();
        }
        if let Some((x, y)) = place.at {
            builder.position(x, y);
        }
        let mut window = builder.build().map_err(|e| e.to_string())?;
        window
            .set_minimum_size(MIN_SIZE.0, MIN_SIZE.1)
            .map_err(|e| e.to_string())?;
        let mut canvas = create_renderer(window, Some(driver)).map_err(|e| e.to_string())?;
        // Panthalassa's own window keeps the focus where the desktop allows it.
        sdl3::hint::set("SDL_WINDOW_ACTIVATE_WHEN_SHOWN", "0");
        canvas.window_mut().show();
        sdl3::hint::set("SDL_WINDOW_ACTIVATE_WHEN_SHOWN", "1");
        let creator = Box::into_raw(Box::new(canvas.texture_creator()));
        // SAFETY: just made from a box, and freed only by `drop`, after the `Gfx` that borrows it.
        let gfx = Gfx::new(canvas, unsafe { &*creator }, fonts);
        Ok(Open {
            gfx: ManuallyDrop::new(gfx),
            creator,
            due: now,
            panel: ui::Rect::new(0.0, 0.0, 0.0, 0.0),
        })
    }

    fn draw(&mut self, game: &str, run: &LiveRun, now: Instant) {
        let (w, h) = self.gfx.fit_at_least(SIZE.0 as f32, SIZE.1 as f32);
        self.gfx.clear(SURFACE);
        self.panel = ui::Rect::new(0.0, 0.0, w, h);
        splits_panel::draw(&mut self.gfx, self.panel, ROW_H, game, run, now);
    }

    /// Where it is now, unless that isn't a place it was given: maximized, fullscreen or minimized.
    fn place(&self) -> Option<Place> {
        let window = self.gfx.window();
        let filled = WindowFlags::MAXIMIZED | WindowFlags::FULLSCREEN | WindowFlags::MINIMIZED;
        let tells = window.subsystem().current_video_driver() != "wayland";
        (!WindowFlags::from(window.window_flags()).intersects(filled)).then(|| Place {
            size: window.size(),
            at: tells.then(|| window.position()),
        })
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        let _gl = KeepCurrent::hold();
        // SAFETY: neither is used again; the `Gfx` goes before the texture creator it borrows.
        unsafe {
            ManuallyDrop::drop(&mut self.gfx);
            drop(Box::from_raw(self.creator));
        }
    }
}

/// Opens the Timer Window for a Run, draws it and closes it again.
pub struct TimerWindow {
    video: VideoSubsystem,
    /// The renderer Panthalassa's own window uses.
    driver: &'static CStr,
    open: Option<Open>,
    /// Its close button was pressed.
    close_asked: bool,
    /// Where it was clicked since the last frame, in logical pixels.
    clicked: Option<(f32, f32)>,
}

impl TimerWindow {
    pub fn new(video: &VideoSubsystem, opengl: bool) -> TimerWindow {
        TimerWindow {
            video: video.clone(),
            driver: if opengl { c"opengl" } else { c"software" },
            open: None,
            close_asked: false,
            clicked: None,
        }
    }

    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    pub(crate) fn id(&self) -> Option<u32> {
        self.open.as_ref().map(|open| open.gfx.window().id())
    }

    /// Whether the mouse is over it.
    pub fn has_mouse(&self) -> bool {
        // SAFETY: plain queries; SDL takes a null window and answers 0.
        let over = unsafe { sdl3::sys::video::SDL_GetWindowID(sdl3::sys::mouse::SDL_GetMouseFocus()) };
        self.id().is_some_and(|id| id == u32::from(over))
    }

    /// Takes an event of a window other than Panthalassa's own.
    pub fn event(&mut self, event: &Event) {
        let Some(open) = self.open.as_ref().filter(|open| {
            let id = open.gfx.window().id();
            event.get_window_id() == Some(id)
        }) else {
            return;
        };
        match *event {
            Event::Window {
                win_event: WindowEvent::CloseRequested,
                ..
            } => self.close_asked = true,
            Event::MouseButtonUp {
                mouse_btn: MouseButton::Left,
                x,
                y,
                ..
            } => self.clicked = Some(open.gfx.to_logical(x, y)),
            _ => {}
        }
    }

    /// A frame of Panthalassa's loop, with `run` the Run going on and its Game's Display Title: opens
    /// the window for a Run, until the player closes it, closes it without one, switches the
    /// comparison clicked in it, and shows its next frame when it is due.
    pub fn frame(&mut self, run: Option<(&str, &mut LiveRun)>, ctx: &Ctx, now: Instant) {
        let Some((game, run)) = run else {
            return self.close(ctx);
        };
        run.window_closed |= std::mem::take(&mut self.close_asked);
        if run.window_closed {
            return self.close(ctx);
        }
        if self.open.is_none() {
            match Open::new(&self.video, self.driver, self.place(ctx), now) {
                Ok(open) => self.open = Some(open),
                Err(e) => {
                    eprintln!("panthalassa: can't open the Timer Window: {e}");
                    run.window_closed = true;
                }
            }
        }
        let Some(open) = &mut self.open else { return };
        if let Some((x, y)) = self.clicked.take()
            && let Some(comparison) = splits_panel::comparison_at(open.panel, ROW_H, run, x, y)
        {
            run.compare_with(comparison);
        }
        if now < open.due || !open.gfx.is_shown() {
            return;
        }
        // Counted from when it was due, or a 60 Hz loop would just miss every other one.
        open.due += INTERVAL;
        if open.due < now {
            open.due = now + INTERVAL;
        }
        let _gl = KeepCurrent::hold();
        open.draw(game, run, now);
        open.gfx.present_unsynced();
    }

    /// Closes it, remembering where it was.
    pub fn close(&mut self, ctx: &Ctx) {
        self.close_asked = false;
        self.clicked = None;
        if let Some(place) = self.open.take().and_then(|open| open.place())
            && let Err(e) = ctx.library.set_timer_window(place)
        {
            eprintln!("panthalassa: can't save the Timer Window's place: {e}");
        }
    }

    /// Where to open it: where it was last, if that still is on a display.
    fn place(&self, ctx: &Ctx) -> Place {
        let last = ctx.library.timer_window().unwrap_or_else(|e| {
            eprintln!("panthalassa: can't read the Timer Window's place: {e}");
            None
        });
        let displays = self.video.displays().unwrap_or_default();
        let displays: Vec<Rect> = displays
            .iter()
            .filter_map(|d| d.get_usable_bounds().ok())
            .collect();
        last.unwrap_or(Place { size: SIZE, at: None }).on(&displays)
    }

    /// Writes what it shows of `run` as a BMP, for screenshot mode.
    pub fn save_bmp(&mut self, run: Option<(&str, &mut LiveRun)>, path: &Path) -> Result<(), String> {
        let (Some(open), Some((game, run))) = (&mut self.open, run) else {
            return Err("--timer-window: no Run is going, so there is no Timer Window".to_owned());
        };
        let _gl = KeepCurrent::hold();
        open.draw(game, run, Instant::now());
        open.gfx.save_bmp(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::speedrun::files;
    use crate::ui::gfx::tests::{Shot, offscreen_canvas};
    use crate::ui::theme::ACCENT;

    #[test]
    fn a_place_opens_where_it_was_only_on_a_display_that_is_still_there() {
        let displays = [Rect::new(0, 0, 1920, 1080), Rect::new(1920, -200, 1080, 1920)];
        let place = |size, at| Place { size, at };
        let second = place((480, 1500), Some((2000, -100)));
        assert_eq!(second.on(&displays), second);
        assert_eq!(second.on(&displays[..1]), place((480, 1080), None));
        let half_out = place((480, 800), Some((-100, 40)));
        assert_eq!(half_out.on(&displays), half_out);
        assert_eq!(place((1, 1), None).on(&displays), place(MIN_SIZE, None));
        for at in [None, Some((-30, 7))] {
            let kept = place((500, 900), at);
            assert_eq!(Place::from_setting(&kept.to_setting()), Some(kept));
        }
        for bad in ["", "480", "480 -1", "480 800 3", "a b"] {
            assert_eq!(Place::from_setting(bad), None, "{bad:?}");
        }
    }

    /// FR-RUN-9: the size is remembered, frames come at most 30 times a second, and Panthalassa's own
    /// window keeps its size and logical height.
    #[test]
    fn it_opens_as_big_as_it_was_closed_and_leaves_the_other_window_alone() {
        let _serial = crate::libretro::tests::serial();
        let dir = tempfile::tempdir().unwrap();
        let path = files::create(dir.path(), "Alpha", "Any%", &["One", "End"]).unwrap();
        let mut run = LiveRun::new(path).unwrap();
        let (sdl, main) = offscreen_canvas(1280, 720);
        let ctx = Ctx::empty();
        let mut timer = TimerWindow::new(&sdl.video().unwrap(), false);
        let zero = Instant::now();
        timer.frame(Some(("Alpha", &mut run)), &ctx, zero);
        // As tall as fits the offscreen display, which is 1024×768.
        assert_eq!(timer.open.as_ref().unwrap().gfx.window().size(), (SIZE.0, 768));

        let mut shown = 0;
        for ms in 1..=1000 {
            let due = timer.open.as_ref().unwrap().due;
            timer.frame(Some(("Alpha", &mut run)), &ctx, zero + Duration::from_millis(ms));
            shown += u32::from(timer.open.as_ref().unwrap().due != due);
        }
        assert!((29..=30).contains(&shown), "{shown} frames in a second");

        let open = timer.open.as_mut().unwrap();
        open.gfx.set_window_size(600, 700);
        // As wide or as tall as the panel asks, never less.
        assert_eq!(open.gfx.fit_at_least(480.0, 800.0), (686.0, 800.0));
        timer.close(&ctx);
        assert_eq!(main.window().size(), (1280, 720));
        assert_eq!(ui::h(), ui::H);
        timer.frame(Some(("Alpha", &mut run)), &ctx, zero);
        assert_eq!(timer.open.as_ref().unwrap().gfx.window().size(), (600, 700));
    }

    /// FR-RUN-6: the only thing a click in the window does.
    #[test]
    fn a_click_on_the_switch_changes_the_comparison_and_one_elsewhere_nothing() {
        use crate::speedrun::{Comparison, Phase};
        use Comparison::{PersonalBest, SumOfBest};

        let _serial = crate::libretro::tests::serial();
        let dir = tempfile::tempdir().unwrap();
        for splits in [&["End"][..], &["Split"; 30]] {
            let path = files::create(dir.path(), "Alpha", &splits.len().to_string(), splits).unwrap();
            let mut run = LiveRun::new(path).unwrap();
            let (sdl, _main) = offscreen_canvas(1280, 720);
            let ctx = Ctx::empty();
            let mut timer = TimerWindow::new(&sdl.video().unwrap(), false);
            let zero = Instant::now();
            timer.frame(Some(("Alpha", &mut run)), &ctx, zero);
            // Not at one window pixel for each logical one.
            timer.open.as_mut().unwrap().gfx.set_window_size(600, 700);
            timer.frame(Some(("Alpha", &mut run)), &ctx, zero + INTERVAL);

            // The middle of the half of the switch that is on, the only part in the accent colour.
            let shown = |timer: &mut TimerWindow, run: &LiveRun| {
                let open = timer.open.as_mut().unwrap();
                open.draw("Alpha", run, zero);
                let shot = Shot::take(&mut open.gfx, dir.path());
                let pixels = (0..shot.w * shot.h).map(|i| (i % shot.w, i / shot.w));
                let accent = [ACCENT.r, ACCENT.g, ACCENT.b];
                let on: Vec<_> = pixels.filter(|&(x, y)| shot.at(x, y) == accent).collect();
                let middle =
                    |all: Vec<u32>| (all.iter().min().unwrap() + all.iter().max().unwrap()) as f32 / 2.0;
                (
                    middle(on.iter().map(|p| p.0).collect()),
                    middle(on.iter().map(|p| p.1).collect()),
                )
            };
            let click = |timer: &mut TimerWindow, run: &mut LiveRun, id, button, (x, y): (f32, f32)| {
                timer.event(&Event::MouseButtonUp {
                    timestamp: 0,
                    window_id: id,
                    which: 0,
                    mouse_btn: button,
                    clicks: 1,
                    x,
                    y,
                });
                timer.frame(Some(("Alpha", run)), &ctx, zero + INTERVAL);
                run.timer().comparison
            };
            let id = timer.id().unwrap();
            let personal_best = shown(&mut timer, &run);
            let mirrored = (600.0 - personal_best.0, personal_best.1);
            let left = MouseButton::Left;
            assert_eq!(click(&mut timer, &mut run, id + 1, left, mirrored), PersonalBest);
            assert_eq!(
                click(&mut timer, &mut run, id, MouseButton::Right, mirrored),
                PersonalBest
            );
            assert_eq!(click(&mut timer, &mut run, id, left, mirrored), SumOfBest);
            let on = shown(&mut timer, &run);
            assert!((on.0 - mirrored.0).abs() < 3.0 && (on.1 - mirrored.1).abs() < 3.0);
            for beside in [(300.0, 100.0), (mirrored.0, mirrored.1 - 40.0), (2.0, mirrored.1)] {
                assert_eq!(click(&mut timer, &mut run, id, left, beside), SumOfBest);
            }
            assert_eq!(click(&mut timer, &mut run, id, left, personal_best), PersonalBest);
            assert_eq!(run.timer().phase(), Phase::Ready);
        }
    }

    /// The Run goes on without a window that can't be opened, and it isn't tried again each frame.
    #[test]
    fn a_run_goes_on_without_a_timer_window_that_cant_open() {
        let _serial = crate::libretro::tests::serial();
        let dir = tempfile::tempdir().unwrap();
        let path = files::create(dir.path(), "Alpha", "Any%", &["One", "End"]).unwrap();
        let mut run = LiveRun::new(path).unwrap();
        let (sdl, _main) = offscreen_canvas(1280, 720);
        let mut timer = TimerWindow::new(&sdl.video().unwrap(), false);
        timer.driver = c"none such";
        timer.frame(Some(("Alpha", &mut run)), &Ctx::empty(), Instant::now());
        assert!(!timer.is_open() && run.window_closed);
    }
}
