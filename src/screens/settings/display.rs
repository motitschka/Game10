//! Settings → Display: Design (FR-UI-10), Startup window mode, Motion,
//! Games per row (FR-UI-7), Show Playtime (FR-UI-8) and Day and evening (FR-UI-4), then the Screens group with each two-screen System's layout (FR-DS-1,
//! FR-NEW-2), all cycled choices like Controls' Menu button style.

use super::{Row, Section};
use crate::cores::{self, ScreenLayouts};
use crate::ctx::Ctx;
use crate::systems::{SYSTEMS, System};
use crate::ui::grid::{MAX_PER_ROW, MIN_PER_ROW};
use crate::ui::input::{Action, Input};
use crate::ui::lcd::{Icon, Lcd};
use crate::ui::nav::Transition;

const DESIGN: usize = 0;
const MODE: usize = 1;
const MOTION: usize = 2;
const PER_ROW: usize = 3;
const PLAYTIME: usize = 4;
const DAYLIGHT: usize = 5;
/// The rows before the Screens group.
const LEADING: usize = 6;

/// The Systems with two screens, in System Order: one layout row each, after Startup window mode.
fn two_screen_systems() -> impl Iterator<Item = (&'static System, &'static ScreenLayouts)> {
    SYSTEMS
        .iter()
        .filter_map(|s| cores::screen_layouts(s).map(|layouts| (s, layouts)))
}

pub struct Display;

impl Section for Display {
    fn name(&self) -> &'static str {
        "Display"
    }

    fn lcd(&self, ctx: &Ctx) -> Lcd {
        Lcd::Light(ctx.evening)
    }

    fn rows(&mut self, ctx: &Ctx) -> Vec<Row> {
        let look = if ctx.minimal { "Minimal" } else { "Full" };
        let design = Row::new("Design")
            .choice(look)
            .sub("Minimal is plain, without the shark and the islands")
            .lcd(Lcd::icon(Icon::Fin, format!("{look} design"), ""));
        let mode = Row::new("Startup window mode")
            .choice(ctx.window_mode.label())
            .sub("Applies the next time Panthalassa starts")
            .lcd(Lcd::icon(Icon::Fin, ctx.window_mode.label(), ""));
        let how = if ctx.animate { "Full" } else { "Reduced" };
        let motion = Row::new("Motion")
            .choice(how)
            .lcd(Lcd::icon(Icon::Fin, format!("{how} motion"), ""))
            .sub("Reduced turns off fades, slides and gliding");
        let per_row = Row::new("Games per row")
            .choice(ctx.games_per_row.to_string())
            .sub("In See all, a System's grid and Search")
            .lcd(Lcd::PerRow(ctx.games_per_row));
        let playtime = Row::new("Show Playtime")
            .choice(ctx.show_playtime.label())
            .sub("Beside the chosen Game in a grid")
            .lcd(Lcd::icon(
                Icon::Clock,
                format!("Playtime {}", ctx.show_playtime.label()),
                "",
            ));
        let daylight = Row::new("Day and evening")
            .choice(ctx.daylight.label())
            .sub("The evening starts at 19:00");
        let layouts = two_screen_systems().enumerate().map(|(i, (system, layouts))| {
            let layout = ctx.screen_layout(system);
            let row = Row::new(layouts.label)
                .choice(layout.label())
                .sub(layout.sub())
                .sub_lines(2)
                .lcd(Lcd::Screens {
                    layout,
                    tall: system.id == "3ds",
                });
            if i == 0 { row.group("Screens") } else { row }
        });
        [design, mode, motion, per_row, playtime, daylight]
            .into_iter()
            .chain(layouts)
            .collect()
    }

    /// Confirm on a row cycles its choice, as Left and Right do in [`Display::handle`].
    fn confirm(&mut self, i: usize, ctx: &mut Ctx) -> Transition {
        cycle(i, true, ctx);
        Transition::None
    }

    /// Left, Right and Confirm cycle the focused row's choice at once. Confirm is handled here so
    /// Settings' own Confirm dispatch, which would otherwise also call [`Display::confirm`],
    /// never runs for it.
    fn handle(&mut self, i: usize, input: Input, ctx: &mut Ctx) -> Option<Transition> {
        let forward = match input {
            Input::Action(Action::Right | Action::Confirm) => true,
            Input::Action(Action::Left) => false,
            _ => return None,
        };
        cycle(i, forward, ctx).then_some(Transition::None)
    }
}

/// Moves row `i`'s choice to the next one, or the previous one, and saves it. False if there is no
/// row `i`.
fn cycle(i: usize, forward: bool, ctx: &mut Ctx) -> bool {
    if i == DESIGN {
        // Two choices: either direction flips it.
        ctx.set_minimal(!ctx.minimal);
        return true;
    }
    if i == MODE {
        let mode = if forward {
            ctx.window_mode.next()
        } else {
            ctx.window_mode.prev()
        };
        ctx.set_window_mode(mode);
        return true;
    }
    if i == MOTION {
        // Two choices: either direction flips it.
        ctx.set_reduced_motion(ctx.animate);
        return true;
    }
    if i == PER_ROW {
        // Between the least and the most, wrapping round like the other choices.
        let n = ctx.games_per_row;
        let next = match forward {
            true if n >= MAX_PER_ROW => MIN_PER_ROW,
            true => n + 1,
            false if n <= MIN_PER_ROW => MAX_PER_ROW,
            false => n - 1,
        };
        ctx.set_games_per_row(next);
        return true;
    }
    if i == PLAYTIME {
        ctx.set_show_playtime(ctx.show_playtime.other());
        return true;
    }
    if i == DAYLIGHT {
        ctx.set_daylight(ctx.daylight.step(if forward { 1 } else { -1 }));
        return true;
    }
    let Some((system, _)) = two_screen_systems().nth(i - LEADING) else {
        return false;
    };
    let layout = ctx.screen_layout(system);
    ctx.set_screen_layout(system, if forward { layout.next() } else { layout.prev() });
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cores::ScreenLayout;
    use crate::screens::settings::Settings;
    use crate::ui::gfx::WindowMode;
    use crate::ui::input::{Action, Input};
    use crate::ui::nav::{Hits, Nav};

    /// Settings in a Nav over a root screen, with the focus on Display's `row`-th row (Display is past
    /// Library, Artwork, BIOS, Cores, Controls and Home).
    fn nav(row: usize) -> Nav {
        let mut nav = Nav::single(Box::new(crate::screens::Stub::new("Home")));
        nav.push(Box::new(Settings::new()));
        act(
            &mut nav,
            &mut Ctx::empty(),
            &[
                Action::Down,
                Action::Down,
                Action::Down,
                Action::Down,
                Action::Down,
                Action::Down,
                Action::Right,
            ],
        );
        act(&mut nav, &mut Ctx::empty(), &vec![Action::Down; row]);
        nav
    }

    fn act(nav: &mut Nav, ctx: &mut Ctx, actions: &[Action]) {
        for &action in actions {
            nav.handle(Input::Action(action), &Hits::default(), ctx);
        }
    }

    /// The Design row flips between Full and Minimal with Right, Left or Confirm, and is saved.
    #[test]
    fn the_design_row_turns_the_minimal_design_on_and_off_and_is_saved() {
        let mut nav = nav(DESIGN);
        let ctx = &mut Ctx::empty();
        for (action, minimal, label) in [
            (Action::Right, true, "Minimal"),
            (Action::Left, false, "Full"),
            (Action::Confirm, true, "Minimal"),
        ] {
            act(&mut nav, ctx, &[action]);
            assert_eq!(ctx.minimal, minimal);
            assert_eq!(ctx.library.minimal().unwrap(), minimal);
            assert_eq!(Display.rows(ctx)[DESIGN].value.as_deref(), Some(label));
        }
        assert_eq!(ctx.window_mode, WindowMode::RememberLast, "untouched");
    }

    #[test]
    fn cycling_the_window_mode_both_ways_saves_it() {
        let mut nav = nav(MODE);
        let ctx = &mut Ctx::empty();
        for style in [
            WindowMode::AlwaysFullscreen,
            WindowMode::AlwaysWindowed,
            WindowMode::RememberLast,
        ] {
            act(&mut nav, ctx, &[Action::Right]);
            assert_eq!(ctx.window_mode, style);
            assert_eq!(ctx.library.window_mode().unwrap(), style);
        }
        for style in [
            WindowMode::AlwaysWindowed,
            WindowMode::AlwaysFullscreen,
            WindowMode::RememberLast,
        ] {
            act(&mut nav, ctx, &[Action::Left]);
            assert_eq!(ctx.window_mode, style);
            assert_eq!(ctx.library.window_mode().unwrap(), style);
        }
        act(&mut nav, ctx, &[Action::Confirm]);
        assert_eq!(ctx.window_mode, WindowMode::AlwaysFullscreen);
        assert_eq!(ctx.library.window_mode().unwrap(), WindowMode::AlwaysFullscreen);
    }

    #[test]
    fn the_screens_group_has_a_layout_row_for_ds_then_3ds_large_and_small_until_changed() {
        let rows = Display.rows(&Ctx::empty());
        let labels: Vec<_> = rows
            .iter()
            .map(|r| (r.label, r.value.as_deref(), r.group))
            .collect();
        assert_eq!(
            labels,
            [
                ("Design", Some("Full"), None),
                ("Startup window mode", Some("Remember last"), None),
                ("Motion", Some("Reduced"), None),
                ("Games per row", Some("6"), None),
                ("Show Playtime", Some("On"), None),
                ("Day and evening", Some("Follow the clock"), None),
                ("DS layout", Some("Large and small"), Some("Screens")),
                ("3DS layout", Some("Large and small"), None),
            ]
        );
        assert!(rows.iter().all(|r| r.choice));
        assert_eq!(
            rows[PLAYTIME].sub.as_deref(),
            Some("Beside the chosen Game in a grid")
        );
        assert_eq!(
            rows[LEADING].sub.as_deref(),
            Some(ScreenLayout::LargeAndSmall.sub())
        );
    }

    /// Down to the DS layout row and Right, Left or Confirm cycle and save DS's layout, which the
    /// row then shows, and leave 3DS's alone; one more Down does the same for 3DS.
    #[test]
    fn cycling_a_layout_row_saves_that_systems_layout() {
        let mut nav = nav(LEADING);
        let ctx = &mut Ctx::empty();
        let saved = |ctx: &Ctx, id| ctx.library.screen_layout(id).unwrap();
        act(&mut nav, ctx, &[Action::Right]);
        assert_eq!(saved(ctx, "nds"), ScreenLayout::SideBySide);
        assert_eq!(saved(ctx, "3ds"), ScreenLayout::LargeAndSmall);
        assert_eq!(Display.rows(ctx)[LEADING].value.as_deref(), Some("Side by side"));
        assert_eq!(
            Display.rows(ctx)[LEADING].sub.as_deref(),
            Some(ScreenLayout::SideBySide.sub())
        );
        act(&mut nav, ctx, &[Action::Confirm]);
        assert_eq!(saved(ctx, "nds"), ScreenLayout::OneScreen);
        act(&mut nav, ctx, &[Action::Right]);
        assert_eq!(saved(ctx, "nds"), ScreenLayout::LargeAndSmall, "wraps around");
        act(&mut nav, ctx, &[Action::Left]);
        assert_eq!(saved(ctx, "nds"), ScreenLayout::OneScreen);
        act(&mut nav, ctx, &[Action::Down, Action::Left]);
        assert_eq!(saved(ctx, "3ds"), ScreenLayout::OneScreen);
        assert_eq!(saved(ctx, "nds"), ScreenLayout::OneScreen);
        assert_eq!(ctx.window_mode, WindowMode::RememberLast, "untouched");
    }

    /// The Motion row flips between Full and Reduced with Right, Left or Confirm, turns
    /// `Ctx::animate` on or off, and is saved.
    #[test]
    fn the_motion_row_turns_animation_on_and_off_and_is_saved() {
        let mut nav = nav(MOTION);
        let ctx = &mut Ctx::empty();
        ctx.animate = true;
        assert_eq!(Display.rows(ctx)[MOTION].value.as_deref(), Some("Full"));
        act(&mut nav, ctx, &[Action::Right]);
        assert!(!ctx.animate);
        assert!(ctx.library.reduced_motion().unwrap());
        assert_eq!(Display.rows(ctx)[MOTION].value.as_deref(), Some("Reduced"));
        act(&mut nav, ctx, &[Action::Left]);
        assert!(ctx.animate);
        assert!(!ctx.library.reduced_motion().unwrap());
        act(&mut nav, ctx, &[Action::Confirm]);
        assert!(!ctx.animate, "Confirm flips it too");
        assert_eq!(ctx.window_mode, WindowMode::RememberLast, "untouched");
    }

    #[test]
    fn the_day_and_evening_row_steps_through_its_choices_and_is_saved() {
        use crate::ui::bay::Daylight;
        let mut nav = nav(DAYLIGHT);
        let ctx = &mut Ctx::empty();
        for daylight in [Daylight::Day, Daylight::Evening, Daylight::Clock] {
            act(&mut nav, ctx, &[Action::Right]);
            assert_eq!(ctx.daylight, daylight);
            assert_eq!(ctx.library.daylight().unwrap(), daylight);
        }
        act(&mut nav, ctx, &[Action::Left, Action::Confirm]);
        assert_eq!(ctx.daylight, Daylight::Clock, "back and on again");
        assert_eq!(
            ctx.show_playtime,
            crate::ui::cover::ShowPlaytime::Grids,
            "untouched"
        );
    }

    /// The Games per row row steps from 5 to 8 with Right and Confirm, back with Left, wraps round
    /// at either end, and is saved.
    #[test]
    fn the_games_per_row_row_steps_from_5_to_8_and_is_saved() {
        let mut nav = nav(PER_ROW);
        let ctx = &mut Ctx::empty();
        for n in [7, 8, 5] {
            act(&mut nav, ctx, &[Action::Right]);
            assert_eq!(ctx.games_per_row, n);
            assert_eq!(ctx.library.games_per_row().unwrap(), n);
        }
        assert_eq!(Display.rows(ctx)[PER_ROW].value.as_deref(), Some("5"));
        act(&mut nav, ctx, &[Action::Left]);
        assert_eq!(ctx.games_per_row, 8, "wraps round backwards too");
        act(&mut nav, ctx, &[Action::Left, Action::Left, Action::Confirm]);
        assert_eq!(ctx.library.games_per_row().unwrap(), 7);
        assert!(
            !ctx.animate && ctx.window_mode == WindowMode::RememberLast,
            "untouched"
        );
    }

    #[test]
    fn the_show_playtime_row_turns_it_off_and_on_and_is_saved() {
        use crate::ui::cover::ShowPlaytime;
        let mut nav = nav(PLAYTIME);
        let ctx = &mut Ctx::empty();
        for (action, show, label) in [
            (Action::Right, ShowPlaytime::Off, "Off"),
            (Action::Left, ShowPlaytime::Grids, "On"),
            (Action::Confirm, ShowPlaytime::Off, "Off"),
        ] {
            act(&mut nav, ctx, &[action]);
            assert_eq!(ctx.show_playtime, show);
            assert_eq!(ctx.library.show_playtime().unwrap(), show);
            assert_eq!(Display.rows(ctx)[PLAYTIME].value.as_deref(), Some(label));
        }
        assert_eq!(ctx.games_per_row, 6, "untouched");
    }
}
