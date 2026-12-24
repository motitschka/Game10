//! The Controller test (US-34, FR-SET-1): a screen pushed from Settings that shows what Panthalassa
//! receives from a controller: the button pressed last on the shark's handheld, the sticks and triggers
//! beside it. Controller
//! buttons don't act here, so a controller leaves by holding Back; Esc and the "‹ Settings" click
//! leave at once.

use sdl3::gamepad::Button as Pad;

use crate::ctx::Ctx;
use crate::screens::behind::{self, Shown};
use crate::session::input::{ALL_BUTTONS, PadState};
use crate::ui::Rect;
use crate::ui::bay::{self, Palette, STEP, words};
use crate::ui::cover::ellipsize;
use crate::ui::desk;
use crate::ui::gfx::{Align, Gfx};
use crate::ui::input::{Action, ButtonStyle, Input, InputKind, button_action, glyph_label};
use crate::ui::lcd::{Lcd, PadPart};
use crate::ui::nav::{Hint, Screen, Transition};
use crate::ui::text::Weight;

/// How long Back must be held on a controller to leave.
const HOLD_TO_EXIT_MS: u64 = 1500;

/// Every button by its name and its place on the handheld's drawing of a controller, if it is there. The
/// face buttons are named as the menus name them.
const NAMES: [(Pad, &str, Option<PadPart>); 15] = [
    (Pad::North, "", Some(PadPart::North)),
    (Pad::East, "", Some(PadPart::East)),
    (Pad::South, "", Some(PadPart::South)),
    (Pad::West, "", Some(PadPart::West)),
    (Pad::DPadUp, "Up", Some(PadPart::Up)),
    (Pad::DPadRight, "Right", Some(PadPart::Right)),
    (Pad::DPadDown, "Down", Some(PadPart::Down)),
    (Pad::DPadLeft, "Left", Some(PadPart::Left)),
    (Pad::LeftShoulder, "L1", Some(PadPart::L1)),
    (Pad::RightShoulder, "R1", Some(PadPart::R1)),
    (Pad::LeftStick, "L3", None),
    (Pad::RightStick, "R3", None),
    (Pad::Back, "Select", None),
    (Pad::Start, "Start", None),
    (Pad::Guide, "Guide", None),
];

/// The buttons that `pad` holds down now, in the order of [`NAMES`].
fn held(pad: &PadState) -> Vec<Pad> {
    let all = NAMES.iter().map(|&(button, _, _)| button);
    all.filter(|&button| pad.is_pressed(button)).collect()
}

/// What the player calls `button`.
fn name(button: Pad, style: ButtonStyle) -> &'static str {
    match NAMES.iter().find(|&&(b, _, _)| b == button) {
        Some((_, "", _)) => {
            button_action(style, button).map_or("", |a| glyph_label(a, InputKind::Controller, style))
        }
        Some((_, name, _)) => name,
        None => "",
    }
}

pub struct ControllerTest {
    hold: HoldToExit,
    /// What the player last used, so the hint names the right way to leave: a controller holds
    /// Back, but on the keyboard Esc leaves at once.
    kind: InputKind,
    /// The buttons held down as of the last tick, and the one that went down last.
    held: Vec<Pad>,
    last: Option<Pad>,
}

impl Default for ControllerTest {
    fn default() -> ControllerTest {
        ControllerTest {
            hold: HoldToExit::default(),
            kind: InputKind::Controller,
            held: Vec::new(),
            last: None,
        }
    }
}

impl ControllerTest {
    pub fn new() -> ControllerTest {
        ControllerTest::default()
    }

    /// Takes in the buttons that `pad` holds down.
    fn follow(&mut self, pad: &PadState) {
        let now = held(pad);
        let fresh = now.iter().find(|b| !self.held.contains(b));
        self.last = fresh.copied().or(self.last);
        self.held = now;
    }

    /// The button pressed last on the handheld, in red while it is down.
    fn lcd(&self, style: ButtonStyle) -> Lcd {
        let Some(last) = self.last else {
            return Lcd::Pad(None, String::new());
        };
        let part = NAMES.iter().find(|&&(b, _, _)| b == last);
        let part = part.and_then(|&(_, _, part)| part.filter(|_| self.held.contains(&last)));
        Lcd::Pad(part, name(last, style).to_owned())
    }
}

/// Times Back held on a controller: since when it has been held, if it is.
#[derive(Debug, Default)]
struct HoldToExit {
    since: Option<u64>,
}

impl HoldToExit {
    /// Whether Back has now been held long enough to leave. Releasing it starts the count over.
    fn update(&mut self, held: bool, now: u64) -> bool {
        if !held {
            self.since = None;
            return false;
        }
        let since = *self.since.get_or_insert(now);
        now.saturating_sub(since) >= HOLD_TO_EXIT_MS
    }
}

/// Whether the button the menus go back with is held on any connected controller.
fn back_held(ctx: &Ctx) -> bool {
    let back = ALL_BUTTONS
        .into_iter()
        .find(|&b| button_action(ctx.button_style, b) == Some(Action::Back));
    back.is_some_and(|b| ctx.controllers.iter().any(|c| c.pad.is_pressed(b)))
}

/// Which controller the screen shows: the last-used one, else the first connected.
fn shown(ctx: &Ctx) -> Option<usize> {
    ctx.last_controller
        .filter(|&i| i < ctx.controllers.len())
        .or((!ctx.controllers.is_empty()).then_some(0))
}

/// A stick as drawn: its position from −1 to 1 on each axis (positive y is down), and whether it
/// is pressed in.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Stick {
    x: f32,
    y: f32,
    pressed: bool,
}

impl Stick {
    fn new(x: i16, y: i16, pressed: bool) -> Stick {
        Stick {
            x: axis(x),
            y: axis(y),
            pressed,
        }
    }

    /// Its position as "x 0.62, y −0.41", in hundredths, never showing −0.00.
    fn readout(&self) -> String {
        format!("x {}, y {}", hundredths(self.x), hundredths(self.y))
    }

    /// Whether it is off centre by at least what the readout shows.
    fn moved(&self) -> bool {
        (self.x * 100.0).round() != 0.0 || (self.y * 100.0).round() != 0.0
    }
}

fn axis(raw: i16) -> f32 {
    (raw as f32 / i16::MAX as f32).clamp(-1.0, 1.0)
}

/// `v` rounded to two decimals, with a true minus sign; rounded first, so a small negative shows as
/// 0.00.
fn hundredths(v: f32) -> String {
    let n = (v * 100.0).round() as i32;
    let sign = if n < 0 { "−" } else { "" };
    format!("{sign}{}.{:02}", n.abs() / 100, n.abs() % 100)
}

/// A trigger as drawn: how far it is pulled, from 0 to 1, and its label with the percentage once
/// it is pulled ("R2 60%").
#[derive(Debug, Clone, PartialEq)]
struct Trigger {
    amount: f32,
    label: String,
}

impl Trigger {
    fn new(name: &str, raw: i16) -> Trigger {
        let amount = (raw as f32 / i16::MAX as f32).clamp(0.0, 1.0);
        let percent = (amount * 100.0).round();
        let label = if percent > 0.0 {
            format!("{name} {percent}%")
        } else {
            name.to_owned()
        };
        Trigger { amount, label }
    }
}

impl Screen for ControllerTest {
    fn title(&self) -> &str {
        "Controller test"
    }

    fn handle(&mut self, input: Input, _: &mut Ctx) -> Transition {
        match input {
            Input::Action(Action::Back) => Transition::Pop,
            _ => Transition::None,
        }
    }

    fn tick(&mut self, ctx: &mut Ctx) -> Transition {
        self.kind = ctx.input_kind;
        if let Some(i) = shown(ctx) {
            self.follow(&ctx.controllers[i].pad);
        }
        if self.hold.update(back_held(ctx), ctx.ticks) {
            Transition::Pop
        } else {
            Transition::None
        }
    }

    fn draw(&mut self, gfx: &mut Gfx<'_>, ctx: &Ctx) {
        const NAME_H: f32 = 64.0;
        const GAP: f32 = 12.0;
        let lcd = Shown::Lcd(self.lcd(ctx.button_style));
        // It looks at whoever holds the controller.
        let at = (desk::LEFT + desk::WIDTH, desk::TOP + 340.0);
        let moment = ctx.behind.desk(ctx, &lcd, at);
        behind::draw_desk(gfx, ctx, &moment.frame, &lcd);
        let look = moment.look;
        gfx.with_layer(moment.words, |gfx| {
            let y = desk::heading(gfx, look, "Controller test", desk::WIDTH);
            let place = (desk::LEFT, y);
            let shown = shown(ctx);
            let text = match shown {
                Some(_) => "Press the buttons on your controller. The handheld shows what arrives.",
                None => "Connect a controller to test it.",
            };
            let mut y = desk::lines(gfx, place, desk::WIDTH, 2, desk::lead(look), text) + 22.0;
            for (i, controller) in ctx.controllers.iter().enumerate() {
                let is_shown = shown == Some(i);
                let on = if is_shown { desk::CHOSEN } else { look };
                let style = words(27, Weight::Bold, on.ink);
                let name = ellipsize(&controller.name, 700.0, |s| gfx.measure(s, style));
                let w = gfx.measure(&name, style).round() + 60.0;
                let r = Rect::new(desk::LEFT, y, w, NAME_H);
                desk::plate(gfx, r, look, is_shown);
                let base = gfx.baseline(r.y, r.h, style);
                gfx.text(r.x + 30.0, base, &name, style, Align::Left);
                y += NAME_H + GAP;
            }
            if let Some(i) = shown {
                draw_axes(gfx, look, y + 18.0, &ctx.controllers[i].pad);
            }
        });
    }

    fn hints(&self) -> Vec<Hint> {
        let text = match self.kind {
            InputKind::Controller => "Hold to exit",
            InputKind::Keyboard => "Back",
        };
        vec![Hint::new(&[Action::Back], text)]
    }

    fn raw_controller(&self) -> bool {
        true
    }
}

/// Draws where the sticks are and how far the triggers are pulled, on a panel each, from `y` down.
fn draw_axes(gfx: &mut Gfx<'_>, look: Palette, y: f32, pad: &PadState) {
    const SIZE: (f32, f32) = (330.0, 330.0);
    const GAP: f32 = 24.0;
    const WELL: f32 = 200.0;
    const CAP: f32 = 48.0;
    let head = words(26, Weight::Bold, look.ink);
    let small = words(23, Weight::Medium, look.ink);
    let sticks = [
        ("Left stick", pad.left_x, pad.left_y, Pad::LeftStick),
        ("Right stick", pad.right_x, pad.right_y, Pad::RightStick),
    ];
    for (i, (name, x, y_, button)) in sticks.into_iter().enumerate() {
        let stick = Stick::new(x, y_, pad.is_pressed(button));
        let r = Rect::new(desk::LEFT + i as f32 * (SIZE.0 + GAP), y, SIZE.0, SIZE.1);
        bay::panel(gfx, r, STEP, look.ink, look.paper);
        let cx = r.x + r.w / 2.0;
        let base = gfx.baseline(r.y + 14.0, 38.0, head);
        gfx.text(cx, base, name, head, Align::Centre);
        let well = Rect::new(cx - WELL / 2.0, r.y + 60.0, WELL, WELL);
        bay::panel(gfx, well, 24.0, look.ink, look.paper.mix(look.ink, 0.14));
        let reach = (WELL - CAP) / 2.0 - 8.0;
        let (px, py) = (cx + stick.x * reach, well.y + WELL / 2.0 + stick.y * reach);
        let cap = Rect::new(px - CAP / 2.0, py - CAP / 2.0, CAP, CAP);
        let lit = stick.pressed || stick.moved();
        let fill = if lit { desk::RED } else { look.ink };
        bay::panel(gfx, cap, 12.0, look.ink, fill);
        let base = gfx.baseline(r.y + r.h - 56.0, 38.0, small);
        gfx.text(cx, base, &stick.readout(), small, Align::Centre);
    }
    let x = desk::LEFT + 2.0 * (SIZE.0 + GAP);
    let r = Rect::new(x, y, desk::LEFT + desk::WIDTH - x, SIZE.1);
    bay::panel(gfx, r, STEP, look.ink, look.paper);
    let triggers = [("L2", pad.left_trigger), ("R2", pad.right_trigger)];
    for (i, (name, raw)) in triggers.into_iter().enumerate() {
        let trigger = Trigger::new(name, raw);
        let y = r.y + 44.0 + i as f32 * 130.0;
        let base = gfx.baseline(y, 38.0, head);
        gfx.text(r.x + 36.0, base, &trigger.label, head, Align::Left);
        let bar = Rect::new(r.x + 36.0, y + 46.0, r.w - 72.0, 40.0);
        desk::bar(gfx, bar, look, trigger.amount);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ctx::Controller;
    use crate::screens::Stub;
    use crate::ui::nav::{Hits, Nav};

    fn ctx_with(pads: &[PadState]) -> Ctx {
        let mut ctx = Ctx::empty();
        ctx.controllers = pads
            .iter()
            .enumerate()
            .map(|(i, &pad)| Controller {
                name: format!("Pad {i}"),
                pad,
            })
            .collect();
        ctx
    }

    fn pressed(button: Pad) -> PadState {
        let mut pad = PadState::default();
        pad.press(button);
        pad
    }

    /// The Controller test pushed over Settings.
    fn nav() -> Nav {
        let mut nav = Nav::single(Box::new(Stub::new("Settings")));
        nav.push(Box::new(ControllerTest::new()));
        nav
    }

    /// Ticks the top screen at `ticks` and returns how many screens are left.
    fn tick_at(nav: &mut Nav, ctx: &mut Ctx, ticks: u64) -> usize {
        ctx.ticks = ticks;
        nav.tick(ctx);
        nav.depth()
    }

    #[test]
    fn the_handheld_shows_the_button_pressed_last_named_as_the_menus_name_it() {
        let style = ButtonStyle::Nintendo;
        let mut test = ControllerTest::new();
        assert_eq!(test.lcd(style), Lcd::Pad(None, String::new()));
        let mut pad = pressed(Pad::DPadLeft);
        test.follow(&pad);
        assert_eq!(test.lcd(style), Lcd::Pad(Some(PadPart::Left), "Left".to_owned()));
        pad.press(Pad::East);
        test.follow(&pad);
        assert_eq!(test.lcd(style), Lcd::Pad(Some(PadPart::East), "A".to_owned()));
        test.follow(&pressed(Pad::DPadLeft));
        assert_eq!(
            test.lcd(style),
            Lcd::Pad(None, "A".to_owned()),
            "let go: named, not lit"
        );
        test.follow(&pressed(Pad::RightStick));
        assert_eq!(test.lcd(style), Lcd::Pad(None, "R3".to_owned()));
    }

    #[test]
    fn face_buttons_are_named_by_the_button_style_and_every_button_has_a_name() {
        let names = |style| [Pad::North, Pad::East, Pad::South, Pad::West].map(|b| name(b, style));
        assert_eq!(names(ButtonStyle::Nintendo), ["X", "A", "B", "Y"]);
        assert_eq!(names(ButtonStyle::PlayStation), ["△", "○", "✕", "□"]);
        for (button, ..) in NAMES {
            assert!(!name(button, ButtonStyle::Xbox).is_empty(), "{button:?}");
        }
    }

    #[test]
    fn sticks_are_normalised_and_read_out_in_hundredths() {
        let stick = Stick::new(
            (0.62 * i16::MAX as f32) as i16,
            (-0.41 * i16::MAX as f32) as i16,
            false,
        );
        assert_eq!(stick.readout(), "x 0.62, y \u{2212}0.41");
        assert!(stick.moved());
        let full = Stick::new(i16::MIN, i16::MAX, false);
        assert_eq!((full.x, full.y), (-1.0, 1.0), "clamped to -1…1");
        assert_eq!(full.readout(), "x \u{2212}1.00, y 1.00");
        let rest = Stick::new(-100, 50, false);
        assert_eq!(rest.readout(), "x 0.00, y 0.00", "never -0.00");
        assert!(!rest.moved());
    }

    #[test]
    fn a_pulled_trigger_shows_its_percentage() {
        let r2 = Trigger::new("R2", (0.6 * i16::MAX as f32) as i16);
        assert_eq!(r2.label, "R2 60%");
        assert!((r2.amount - 0.6).abs() < 0.001);
        let l2 = Trigger::new("L2", 0);
        assert_eq!((l2.amount, l2.label.as_str()), (0.0, "L2"));
        assert_eq!(Trigger::new("L2", i16::MAX).label, "L2 100%");
    }

    #[test]
    fn without_a_controller_nothing_is_shown_and_nothing_leaves() {
        let ctx = &mut ctx_with(&[]);
        assert_eq!(shown(ctx), None);
        let mut nav = nav();
        assert_eq!(tick_at(&mut nav, ctx, 0), 2);
        assert_eq!(tick_at(&mut nav, ctx, 5000), 2);
    }

    #[test]
    fn the_last_used_controller_is_shown_else_the_first() {
        let ctx = &mut ctx_with(&[PadState::default(), PadState::default()]);
        assert_eq!(shown(ctx), Some(0));
        ctx.last_controller = Some(1);
        assert_eq!(shown(ctx), Some(1));
        ctx.last_controller = Some(2);
        assert_eq!(shown(ctx), Some(0), "one since disconnected");
    }

    #[test]
    fn holding_back_on_any_controller_for_1500_ms_leaves() {
        let ctx = &mut ctx_with(&[PadState::default(), pressed(Pad::South)]);
        let mut nav = nav();
        assert!(nav.top().raw_controller());
        assert_eq!(tick_at(&mut nav, ctx, 1000), 2);
        assert_eq!(tick_at(&mut nav, ctx, 2499), 2);
        assert_eq!(tick_at(&mut nav, ctx, 2500), 1);
        assert_eq!(nav.top().title(), "Settings");
    }

    #[test]
    fn holding_back_leaves_with_the_xbox_style_too_where_back_is_east_not_south() {
        {
            let ctx = &mut ctx_with(&[pressed(Pad::East)]);
            ctx.button_style = ButtonStyle::Xbox;
            let mut nav = nav();
            assert_eq!(tick_at(&mut nav, ctx, 0), 2);
            assert_eq!(tick_at(&mut nav, ctx, 1500), 1, "East is Back on Xbox");
        }
        let ctx = &mut ctx_with(&[pressed(Pad::South)]);
        ctx.button_style = ButtonStyle::Xbox;
        let mut nav = nav();
        assert_eq!(tick_at(&mut nav, ctx, 0), 2);
        assert_eq!(
            tick_at(&mut nav, ctx, 1500),
            2,
            "South is Confirm on Xbox, not Back"
        );
    }

    #[test]
    fn only_back_counts_as_holding_to_exit() {
        let ctx = &mut ctx_with(&[pressed(Pad::East)]);
        let mut nav = nav();
        assert_eq!(tick_at(&mut nav, ctx, 0), 2);
        assert_eq!(tick_at(&mut nav, ctx, 2000), 2);
    }

    #[test]
    fn releasing_back_starts_the_count_over() {
        let ctx = &mut ctx_with(&[pressed(Pad::South)]);
        let mut nav = nav();
        assert_eq!(tick_at(&mut nav, ctx, 0), 2);
        assert_eq!(tick_at(&mut nav, ctx, 1400), 2);
        ctx.controllers[0].pad = PadState::default();
        assert_eq!(tick_at(&mut nav, ctx, 1450), 2);
        ctx.controllers[0].pad = pressed(Pad::South);
        assert_eq!(tick_at(&mut nav, ctx, 1500), 2);
        assert_eq!(tick_at(&mut nav, ctx, 2999), 2);
        assert_eq!(tick_at(&mut nav, ctx, 3000), 1);
    }

    #[test]
    fn esc_leaves_at_once() {
        let ctx = &mut ctx_with(&[]);
        let mut nav = nav();
        nav.handle(Input::Action(Action::Back), &Hits::default(), ctx);
        assert_eq!((nav.depth(), nav.top().title()), (1, "Settings"));
    }

    #[test]
    fn the_hint_bar_shows_only_hold_to_exit() {
        assert_eq!(
            ControllerTest::new().hints(),
            vec![Hint::new(&[Action::Back], "Hold to exit")]
        );
    }

    #[test]
    fn the_hint_names_hold_to_exit_on_a_controller_and_back_on_the_keyboard() {
        let ctx = &mut ctx_with(&[]);
        let mut nav = nav();
        ctx.input_kind = InputKind::Controller;
        tick_at(&mut nav, ctx, 0);
        assert_eq!(
            nav.top().hints(),
            vec![Hint::new(&[Action::Back], "Hold to exit")]
        );

        ctx.input_kind = InputKind::Keyboard;
        tick_at(&mut nav, ctx, 0);
        assert_eq!(nav.top().hints(), vec![Hint::new(&[Action::Back], "Back")]);
    }
}
