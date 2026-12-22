//! The splits panel: a Run's Splits, running time, Personal Best and Sum of Best (FR-RUN-6), after
//! `splits_panel` in `design/generate_mockups.py`. It reads only the [`LiveRun`] and draws in the
//! rect it is given, over whatever background is there, so any window can show it. [`draw`] is the
//! full panel, [`draw_compact`] the small one for over a corner of a Game's picture.

use std::time::Instant;

use crate::speedrun::live::{Control, LiveRun};
use crate::speedrun::{Comparison, Phase, Standing, TimeSpan, Timer};
use crate::ui::cover::ellipsize;
use crate::ui::gfx::{Align, Gfx, TextStyle};
use crate::ui::text::Weight;
use crate::ui::theme::{ACCENT, BEHIND, BEST, Colour, DIM, LINE, MUTED, SUCCESS, SURFACE2, TEXT};
use crate::ui::{Rect, chrome};

/// The full panel's height above and below its rows.
const HEADER_H: f32 = 96.0;
const FOOTER_H: f32 = 328.0;
/// The last line of an external Run's footer (FR-RUN-14), which is this much taller for it.
const KEYS_NOTE: &str = "Keys need this window focused. The controller always splits.";
const KEYS_NOTE_H: f32 = 28.0;

/// The compact panel's row height, its height above and below its rows, and the most rows it has:
/// few, as it covers the Game.
const COMPACT_ROW_H: f32 = 30.0;
const COMPACT_HEADER_H: f32 = 44.0;
const COMPACT_FOOTER_H: f32 = 110.0;
const COMPACT_ROWS: usize = 6;

/// How the rows look: distances from the panel's edges, and font sizes.
struct RowLook {
    h: f32,
    /// The edges of the current Split's highlight.
    inset: f32,
    name_x: f32,
    /// The right edges of the times and of the differences, from the panel's.
    time_right: f32,
    delta_right: f32,
    font: u16,
    delta_font: u16,
}

/// The height [`draw_compact`] needs for `run`.
pub fn compact_height(run: &LiveRun) -> f32 {
    let rows = run.timer().split_count().min(COMPACT_ROWS);
    COMPACT_HEADER_H + rows as f32 * COMPACT_ROW_H + COMPACT_FOOTER_H
}

/// Draws the full panel in `r`, with as many Splits, each `row_h` tall, as fit. `game` is the
/// Game's Display Title.
pub fn draw(gfx: &mut Gfx<'_>, r: Rect, row_h: f32, game: &str, run: &LiveRun, now: Instant) {
    let timer = run.timer();
    let (left, right, w) = (r.x + 24.0, r.x + r.w - 24.0, r.w - 48.0);
    let title = TextStyle::new(22, Weight::ExtraBold, TEXT);
    text_within(gfx, left, r.y + 38.0, game, title, w);
    let attempt = TextStyle::new(16, Weight::Medium, MUTED);
    let label = format!("Attempt {}", run.attempt());
    let attempt_w = gfx.text(right, r.y + 66.0, &label, attempt, Align::Right);
    let category = TextStyle::new(18, Weight::SemiBold, MUTED);
    text_within(
        gfx,
        left,
        r.y + 66.0,
        run.category(),
        category,
        w - attempt_w - 16.0,
    );
    gfx.fill_rect(Rect::new(left, r.y + 88.0, w, 1.0), LINE);

    let look = RowLook {
        h: row_h,
        inset: 12.0,
        name_x: 28.0,
        time_right: 24.0,
        delta_right: 150.0,
        font: 20,
        delta_font: 18,
    };
    let top = r.y + HEADER_H;
    rows(gfx, Rect { y: top, ..r }, fit(r, row_h, run), &look, timer);
    let t = footer_top(r, row_h, run);

    gfx.fill_rect(Rect::new(left, t, w, 1.0), LINE);
    running_time(gfx, right, t + 92.0, timer.time(now), (80, 46));
    let muted = TextStyle::new(18, Weight::Medium, MUTED);
    let bold = TextStyle::new(18, Weight::Bold, TEXT);
    for (y, label, time) in [
        (t + 138.0, "Personal Best", timer.personal_best()),
        (t + 170.0, "Sum of Best", timer.sum_of_best()),
    ] {
        gfx.text(left, y, label, muted, Align::Left);
        gfx.text(right, y, &time_label(time), bold, Align::Right);
    }

    let mut x = left;
    for c in "COMPARE AGAINST".chars() {
        let style = TextStyle::new(12, Weight::Bold, MUTED);
        x += gfx.text(x, t + 212.0, &c.to_string(), style, Align::Left) + 1.5;
    }
    gfx.fill_round_rect(Rect::new(left, t + 224.0, w, 40.0), 20.0, SURFACE2);
    for (half, comparison) in switch(r, t) {
        let on = timer.comparison == comparison;
        if on {
            gfx.fill_round_rect(
                Rect::new(half.x + 4.0, half.y + 4.0, half.w - 8.0, half.h - 8.0),
                16.0,
                ACCENT,
            );
        }
        let style = if on {
            TextStyle::new(16, Weight::Bold, TEXT)
        } else {
            TextStyle::new(16, Weight::Medium, MUTED)
        };
        gfx.text(
            half.x + half.w / 2.0,
            t + 250.0,
            comparison.label(),
            style,
            Align::Centre,
        );
    }

    let mut x = left;
    x += chrome::glyph(gfx, x, t + 300.0, run.pad_split_label()) + 10.0;
    let or = TextStyle::new(16, Weight::Medium, DIM);
    x += gfx.text(x, t + 306.0, "or", or, Align::Left) + 10.0;
    x += chrome::glyph(gfx, x, t + 300.0, &run.key_label(Control::Split)) + 14.0;
    let split = TextStyle::new(16, Weight::Medium, MUTED);
    gfx.text(x, t + 306.0, "Split", split, Align::Left);
    if run.external {
        gfx.text(left, t + 338.0, KEYS_NOTE, keys_note(), Align::Left);
    }
}

fn keys_note() -> TextStyle {
    TextStyle::new(14, Weight::Medium, DIM)
}

/// How many Splits, each `row_h` tall, `run`'s full panel has room for in `r`.
fn fit(r: Rect, row_h: f32, run: &LiveRun) -> usize {
    let footer = FOOTER_H + if run.external { KEYS_NOTE_H } else { 0.0 };
    ((r.h - HEADER_H - footer) / row_h).max(0.0) as usize
}

/// Where what is below the full panel's Splits starts.
fn footer_top(r: Rect, row_h: f32, run: &LiveRun) -> f32 {
    r.y + HEADER_H + shown(run.timer().split_count(), fit(r, row_h, run)) as f32 * row_h + 8.0
}

/// The halves of the full panel's comparison switch in `r`, with its footer at `t`.
fn switch(r: Rect, t: f32) -> [(Rect, Comparison); 2] {
    let half = (r.w - 48.0) / 2.0;
    let at = |x| Rect::new(x, t + 224.0, half, 40.0);
    [
        (at(r.x + 24.0), Comparison::PersonalBest),
        (at(r.x + 24.0 + half), Comparison::SumOfBest),
    ]
}

/// The comparison a click at (`x`, `y`) chooses in the panel [`draw`] drew with the same `r` and
/// `row_h`; `None` beside its switch.
pub fn comparison_at(r: Rect, row_h: f32, run: &LiveRun, x: f32, y: f32) -> Option<Comparison> {
    let halves = switch(r, footer_top(r, row_h, run));
    let hit = halves.into_iter().find(|(half, _)| half.contains(x, y));
    hit.map(|(_, comparison)| comparison)
}

/// Draws the compact panel at the top of `r`, [`compact_height`] tall. The time it compares with is
/// the marked one of the two at its bottom.
pub fn draw_compact(gfx: &mut Gfx<'_>, r: Rect, run: &LiveRun, now: Instant) {
    let timer = run.timer();
    let (left, right, w) = (r.x + 16.0, r.x + r.w - 16.0, r.w - 32.0);
    let attempt = TextStyle::new(13, Weight::Medium, MUTED);
    let label = format!("Attempt {}", run.attempt());
    let attempt_w = gfx.text(right, r.y + 27.0, &label, attempt, Align::Right);
    let category = TextStyle::new(16, Weight::Bold, TEXT);
    text_within(
        gfx,
        left,
        r.y + 27.0,
        run.category(),
        category,
        w - attempt_w - 12.0,
    );
    gfx.fill_rect(Rect::new(left, r.y + 40.0, w, 1.0), LINE);

    let look = RowLook {
        h: COMPACT_ROW_H,
        inset: 8.0,
        name_x: 18.0,
        time_right: 16.0,
        delta_right: 100.0,
        font: 16,
        delta_font: 14,
    };
    let top = r.y + COMPACT_HEADER_H;
    let t = top + rows(gfx, Rect { y: top, ..r }, COMPACT_ROWS, &look, timer) + 4.0;

    gfx.fill_rect(Rect::new(left, t, w, 1.0), LINE);
    running_time(gfx, right, t + 46.0, timer.time(now), (44, 26));
    for (y, comparison, time) in [
        (t + 72.0, Comparison::PersonalBest, timer.personal_best()),
        (t + 94.0, Comparison::SumOfBest, timer.sum_of_best()),
    ] {
        let on = timer.comparison == comparison;
        if on {
            gfx.fill_round_rect(Rect::new(left - 8.0, y - 12.0, 3.0, 14.0), 1.5, ACCENT);
        }
        let label = TextStyle::new(14, Weight::Medium, if on { TEXT } else { MUTED });
        gfx.text(left, y, comparison.label(), label, Align::Left);
        let bold = TextStyle::new(14, Weight::Bold, TEXT);
        gfx.text(right, y, &time_label(time), bold, Align::Right);
    }
}

/// Draws up to `fit` rows of `timer`'s Splits from the top of `r`, and returns their height.
fn rows(gfx: &mut Gfx<'_>, r: Rect, fit: usize, look: &RowLook, timer: &Timer) -> f32 {
    let splits = timer.rows();
    let current = timer.current();
    let done = match timer.phase() {
        Phase::Ready => 0,
        Phase::Running => current.unwrap_or_default(),
        Phase::Finished => splits.len(),
    };
    let shown = visible(splits.len(), done, fit);
    let mut before = None;
    for (k, &i) in shown.iter().enumerate() {
        let (row, y) = (&splits[i], r.y + k as f32 * look.h);
        let base = y + look.h / 2.0 + f32::from(look.font) * 0.35;
        let on = current == Some(i);
        if on {
            let bar = Rect::new(r.x + look.inset, y + 3.0, r.w - 2.0 * look.inset, look.h - 6.0);
            gfx.fill_round_rect(bar, 10.0_f32.min(bar.h / 4.0), SURFACE2);
            let mark = look.h * 0.375;
            gfx.fill_round_rect(
                Rect::new(bar.x, y + (look.h - mark) / 2.0, 4.0, mark),
                2.0,
                ACCENT,
            );
        }
        // The last Split isn't the next one after the rows above it.
        if before.is_some_and(|before| before + 1 != i) {
            let line = Rect::new(r.x + look.time_right, y, r.w - 2.0 * look.time_right, 1.0);
            gfx.fill_rect(line, LINE);
        }
        before = Some(i);

        let right = r.x + r.w - look.time_right;
        let (time, weight, ink) = if i < done {
            (row.time, Weight::SemiBold, TEXT)
        } else {
            (row.comparison, Weight::Medium, MUTED)
        };
        let style = TextStyle::new(look.font, weight, ink);
        let mut end = right - gfx.text(right, base, &time_label(time), style, Align::Right);
        if let (Some(delta), Some(standing)) = (row.delta, row.standing) {
            let style = TextStyle::new(look.delta_font, Weight::Bold, standing_colour(standing));
            // The mockup's minus sign, as wide as the plus.
            let label = format!("{delta:+}").replace('-', "\u{2212}");
            end = r.x + r.w - look.delta_right;
            end -= gfx.text(end, base, &label, style, Align::Right);
        }
        let weight = if on { Weight::Bold } else { Weight::Medium };
        let ink = if on || i < done { TEXT } else { MUTED };
        let x = r.x + look.name_x;
        let style = TextStyle::new(look.font, weight, ink);
        text_within(gfx, x, base, row.name, style, end - 12.0 - x);
    }
    shown.len() as f32 * look.h
}

/// How many of `total` Splits show in `fit` rows: at least two, if there are.
fn shown(total: usize, fit: usize) -> usize {
    fit.max(2).min(total)
}

/// Which of `total` Splits show in `fit` rows once `done` of them are done: the ones around the
/// current Split, then always the last.
fn visible(total: usize, done: usize, fit: usize) -> Vec<usize> {
    let fit = shown(total, fit);
    let start = done.saturating_sub((fit - 1) / 2).min(total - fit);
    (start..start + fit - 1).chain([total - 1]).collect()
}

/// Draws the running time with its end at `right`, its hundredths in the smaller of the font sizes
/// `sizes`. It changes every frame and [`Gfx::text`] keeps a texture for each string, so each
/// character is drawn on its own; digits are all equally wide, so the time doesn't jitter.
fn running_time(gfx: &mut Gfx<'_>, right: f32, base: f32, time: TimeSpan, sizes: (u16, u16)) {
    let text = time.to_string();
    let hundredths = text.len() - 3;
    let mut x = right;
    for (at, c) in text.char_indices().rev() {
        let size = if at < hundredths { sizes.0 } else { sizes.1 };
        let style = TextStyle::new(size, Weight::ExtraBold, TEXT);
        let w = if c.is_ascii_digit() {
            ('0'..='9')
                .map(|digit| gfx.measure(digit.encode_utf8(&mut [0; 4]), style))
                .fold(0.0, f32::max)
        } else {
            gfx.measure(c.encode_utf8(&mut [0; 4]), style)
        };
        gfx.text(
            x - w / 2.0,
            base,
            c.encode_utf8(&mut [0; 4]),
            style,
            Align::Centre,
        );
        x -= w;
    }
}

fn text_within(gfx: &mut Gfx<'_>, x: f32, y: f32, text: &str, style: TextStyle, max_w: f32) {
    let text = ellipsize(text, max_w, |s| gfx.measure(s, style));
    gfx.text(x, y, &text, style, Align::Left);
}

fn time_label(time: Option<TimeSpan>) -> String {
    time.map_or_else(|| "—".to_owned(), |time| time.to_string())
}

fn standing_colour(standing: Standing) -> Colour {
    match standing {
        Standing::Ahead => SUCCESS,
        Standing::Behind => BEHIND,
        Standing::BestSegment => BEST,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_category_that_fits_shows_every_split() {
        for done in 0..=4 {
            assert_eq!(visible(4, done, 9), [0, 1, 2, 3]);
        }
        assert_eq!(visible(1, 0, 9), [0]);
    }

    #[test]
    fn a_long_category_shows_the_splits_around_the_current_one_and_always_the_last() {
        assert_eq!(visible(20, 0, 6), [0, 1, 2, 3, 4, 19]);
        assert_eq!(visible(20, 10, 6), [8, 9, 10, 11, 12, 19]);
        assert_eq!(visible(20, 20, 6), [14, 15, 16, 17, 18, 19]);
        for (total, fit) in [(20, 6), (7, 6), (30, 9), (5, 0), (3, 2)] {
            for current in 0..total {
                let shown = visible(total, current, fit);
                assert_eq!(shown.len(), fit.max(2));
                assert!(shown.is_sorted_by(|a, b| a < b), "{shown:?}");
                assert!(shown.contains(&current) && shown.ends_with(&[total - 1]));
            }
        }
    }

    /// FR-RUN-14: only an external Run's panel says when the keys work, on a line that fits below
    /// everything else however many Splits there are.
    #[test]
    fn an_external_runs_panel_says_when_the_keys_work() {
        use crate::speedrun::files;
        use crate::ui::gfx::tests::{Shot, offscreen_canvas};
        use crate::ui::text::Fonts;

        let _serial = crate::libretro::tests::serial();
        let dir = tempfile::tempdir().unwrap();
        let (_sdl, canvas) = offscreen_canvas(1920, 1080);
        let creator = canvas.texture_creator();
        let mut gfx = Gfx::new(canvas, &creator, Fonts::new().unwrap());
        let w = gfx.measure(KEYS_NOTE, keys_note());
        assert!(w <= 480.0 - 48.0, "{w} wide");
        // The shorter one has room for eight Splits, but not for the note below them too.
        for (splits, h) in [(1, 800.0), (8, 800.0), (30, 800.0), (8, 776.0), (30, 776.0)] {
            let r = Rect::new(0.0, 0.0, 480.0, h);
            let path = files::create(
                dir.path(),
                "Alpha",
                &format!("{splits} {h}"),
                &vec!["Split"; splits],
            )
            .unwrap();
            let mut run = LiveRun::new(path).unwrap();
            // The lowest row of pixels drawn on, and the footer's top.
            let mut drawn = |external| {
                run.external = external;
                gfx.clear(Colour::hex(0x000000));
                draw(&mut gfx, r, 44.0, "Alpha", &run, Instant::now());
                let shot = Shot::take(&mut gfx, dir.path());
                let ink = |y: &u32| (0..480).any(|x| shot.at(x, *y) != [0; 3]);
                (
                    (0..1080).rev().find(ink).unwrap() as f32,
                    footer_top(r, 44.0, &run),
                )
            };
            let (bottom, top) = drawn(false);
            assert!(bottom < top + 320.0, "{splits} Splits: nothing below Split");
            let (bottom, top) = drawn(true);
            assert!(
                bottom > top + 320.0 && bottom < r.h - 4.0,
                "{splits} Splits: {bottom}"
            );
        }
    }

    /// FR-RUN-6: a new Best Segment is gold though it is ahead too, then green and red; what isn't
    /// done yet has no difference.
    #[test]
    fn both_panels_colour_the_differences() {
        use crate::speedrun::{Run, files};
        use crate::ui::gfx::tests::{Shot, offscreen_canvas};
        use crate::ui::text::Fonts;
        use std::time::{Duration, UNIX_EPOCH};

        let _serial = crate::libretro::tests::serial();
        let dir = tempfile::tempdir().unwrap();
        let path = files::create(dir.path(), "Alpha", "Any%", &["One", "Two", "Three", "End"]).unwrap();
        let personal_best = Run {
            started: UNIX_EPOCH,
            ended: UNIX_EPOCH + Duration::from_secs(40),
            splits: [10, 20, 30, 40]
                .map(|s| Some(TimeSpan::from_millis(s * 1000)))
                .to_vec(),
        };
        files::record(&path, &personal_best).unwrap();
        let mut run = LiveRun::new(path).unwrap();
        let zero = Instant::now();
        let at = |seconds| zero + Duration::from_secs(seconds);
        for seconds in [0, 5, 17, 31] {
            run.apply(Control::Split, at(seconds), UNIX_EPOCH);
        }

        let (_sdl, canvas) = offscreen_canvas(1920, 1080);
        let creator = canvas.texture_creator();
        let mut gfx = Gfx::new(canvas, &creator, Fonts::new().unwrap());
        gfx.clear(Colour::hex(0x000000));
        draw(
            &mut gfx,
            Rect::new(0.0, 0.0, 480.0, 1000.0),
            64.0,
            "Alpha",
            &run,
            at(32),
        );
        let compact = Rect::new(960.0, 0.0, 320.0, compact_height(&run));
        draw_compact(&mut gfx, compact, &run, at(32));
        let shot = Shot::take(&mut gfx, dir.path());
        let found = |x: std::ops::Range<u32>, y: f32, h: f32| {
            let near = |rgb: [u8; 3], c: Colour| {
                let c = [c.r, c.g, c.b];
                rgb.iter().zip(c).all(|(a, b)| a.abs_diff(b) <= 2)
            };
            let has = |c| {
                x.clone()
                    .any(|x| (y as u32..(y + h) as u32).any(|y| near(shot.at(x, y), c)))
            };
            [BEST, SUCCESS, BEHIND].map(has)
        };
        let expected = [
            [true, false, false],
            [false, true, false],
            [false, false, true],
            [false; 3],
        ];
        for (i, expected) in expected.into_iter().enumerate() {
            let (y, compact_y) = (i as f32 * 64.0, i as f32 * COMPACT_ROW_H);
            assert_eq!(found(0..480, HEADER_H + y, 64.0), expected, "row {i}");
            assert_eq!(
                found(960..1280, COMPACT_HEADER_H + compact_y, COMPACT_ROW_H),
                expected,
                "compact row {i}"
            );
        }
    }
}
