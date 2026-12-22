//! A Category being run: its timer, the controls that drive it (FR-RUN-5) and when its Runs are
//! written to its file. It knows nothing about how the Game itself runs. Time is passed in.

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use sdl3::event::Event;
use sdl3::gamepad::Button as Pad;
use sdl3::keyboard::Scancode;

use super::bindings::{key_name, pad_name};
use super::files;
use super::timer::{Comparison, Phase, Timer};
use crate::session::input::{PadState, is_chord};
use crate::ui::input::ButtonStyle;

/// A second press of Split this soon after the last one is taken for a bounce and ignored.
pub const DOUBLE_PRESS: Duration = Duration::from_millis(300);

/// What the runner can do to the timer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Control {
    Split,
    Undo,
    Skip,
    Reset,
}

/// Which keys and which controller button are the timer's: the one place they are listed. Settings →
/// Speedrun controls changes them (see [`super::bindings`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bindings {
    pub keys: [(Scancode, Control); 4],
    /// Splits, and never reaches the Game during a Run.
    pub pad_split: Pad,
}

impl Default for Bindings {
    fn default() -> Bindings {
        Bindings {
            keys: [
                (Scancode::Kp1, Control::Split),
                (Scancode::Kp8, Control::Undo),
                (Scancode::Kp2, Control::Skip),
                (Scancode::Kp3, Control::Reset),
            ],
            // SDL's name for the Share button of Xbox pads and the Capture button of Nintendo's.
            pad_split: Pad::Misc1,
        }
    }
}

/// The Category's file around a finished Run written to it, so Undo split can take that back.
#[derive(Debug)]
struct Kept {
    before: Vec<u8>,
    after: Vec<u8>,
}

#[derive(Debug)]
pub struct LiveRun {
    path: PathBuf,
    category: String,
    /// The attempts recorded before this Run.
    attempts: u32,
    timer: Timer,
    bindings: Bindings,
    /// The names of the controller's buttons.
    style: ButtonStyle,
    /// The controls held in the last frame; `None` before the first, whose presses don't count.
    held: Option<Vec<Control>>,
    last_split: Option<Instant>,
    /// Set while the finished Run on the timer is in the file already.
    kept: Option<Kept>,
    failed: bool,
    /// Whether the Game runs in its Standalone Emulator, beside which the keys work only while a
    /// window of Panthalassa's has the focus (FR-RUN-14).
    pub external: bool,
    /// Whether the splits panel shows over the Game (FR-RUN-11).
    pub panel_shown: bool,
    /// Whether the player closed the Timer Window, which stays closed until the next Run started
    /// from the Speedrun Page.
    pub window_closed: bool,
}

impl LiveRun {
    /// Gets the Category at `path` ready to run. `Err` is the message to show.
    pub fn new(path: PathBuf) -> Result<LiveRun, String> {
        let category = files::load(&path).map_err(|e| format!("Can't read {}: {e}", path.display()))?;
        let timer = Timer::new(&category, Comparison::default())
            .ok_or_else(|| format!("{} has no Splits.", category.name()))?;
        Ok(LiveRun {
            path,
            category: category.name().to_owned(),
            attempts: category.attempt_count(),
            timer,
            bindings: Bindings::default(),
            style: ButtonStyle::default(),
            held: None,
            last_split: None,
            kept: None,
            failed: false,
            external: false,
            panel_shown: true,
            window_closed: false,
        })
    }

    /// The same Run, driven by `bindings` rather than the defaults, their button named in `style`.
    pub fn with_bindings(self, bindings: Bindings, style: ButtonStyle) -> LiveRun {
        LiveRun {
            bindings,
            style,
            ..self
        }
    }

    pub fn timer(&self) -> &Timer {
        &self.timer
    }

    pub fn category(&self) -> &str {
        &self.category
    }

    /// The number of the Run on the timer, or of the next one.
    pub fn attempt(&self) -> u32 {
        self.attempts + 1
    }

    /// Whether the last Run to end couldn't be written to the Category's file.
    pub fn failed(&self) -> bool {
        self.failed
    }

    pub fn compare_with(&mut self, comparison: Comparison) {
        self.timer.comparison = comparison;
    }

    /// Whether `control` would do anything now.
    pub fn can(&self, control: Control) -> bool {
        let done = match self.timer.phase() {
            Phase::Ready => return control == Control::Split,
            Phase::Running => self.timer.current().unwrap_or_default(),
            Phase::Finished => self.timer.split_count(),
        };
        match control {
            Control::Split => done < self.timer.split_count(),
            Control::Undo => done > 0,
            Control::Skip => done + 1 < self.timer.split_count(),
            Control::Reset => true,
        }
    }

    /// The key for `control`, as the player reads it: "Numpad 1".
    pub fn key_label(&self, control: Control) -> String {
        let key = self.bindings.keys.iter().find(|(_, c)| *c == control);
        key.map_or(String::new(), |(key, _)| key_name(*key))
    }

    /// The controller button that splits ([`Bindings::pad_split`]), as the player reads it.
    pub fn pad_split_label(&self) -> &'static str {
        pad_name(self.bindings.pad_split, self.style)
    }

    /// Carries out the controls pressed since the last frame.
    pub fn poll(
        &mut self,
        pads: &[(usize, PadState)],
        down: impl Fn(Scancode) -> bool,
        now: Instant,
        date: SystemTime,
    ) {
        let mut held = self.held_in(pads, down);
        let before = self.held.replace(held.clone()).unwrap_or_else(|| held.clone());
        held.dedup();
        for control in held.into_iter().filter(|control| !before.contains(control)) {
            self.apply(control, now, date);
        }
    }

    /// The controls held on `pads` and the keys `down` reports held.
    fn held_in(&self, pads: &[(usize, PadState)], down: impl Fn(Scancode) -> bool) -> Vec<Control> {
        let keys = self.bindings.keys.iter().filter(|(key, _)| down(*key));
        let mut held: Vec<Control> = keys.map(|(_, control)| *control).collect();
        if pads
            .iter()
            .any(|(_, pad)| pad.is_pressed(self.bindings.pad_split))
        {
            held.push(Control::Split);
        }
        held
    }

    /// Notes the controls held without carrying them out, after the [`LiveRun::event`]s that did:
    /// one still held when polling goes on isn't pressed again.
    pub fn note_held(&mut self, pads: &[(usize, PadState)], down: impl Fn(Scancode) -> bool) {
        self.held = Some(self.held_in(pads, down));
    }

    /// Carries out the control that `event`, which happened at `at`, presses, if any: what
    /// [`LiveRun::poll`] is for a Run without frames of its own to poll in.
    pub fn event(&mut self, event: &Event, at: Instant, date: SystemTime) {
        let control = match *event {
            Event::GamepadButtonDown { button, .. } if button == self.bindings.pad_split => {
                Some(Control::Split)
            }
            Event::KeyDown {
                scancode: Some(pressed),
                repeat: false,
                ..
            } => {
                let bound = self.bindings.keys.iter().find(|(key, _)| *key == pressed);
                bound.map(|(_, control)| *control)
            }
            _ => None,
        };
        if let Some(control) = control {
            self.apply(control, at, date);
        }
    }

    /// `pads` as the Game may see them: without the Split button. Only Select stays while Start is
    /// held with it, so that they open the Pause Menu even when Select splits; the two never reach
    /// the Core together either way.
    pub fn for_game(&self, pads: &[(usize, PadState)]) -> Vec<(usize, PadState)> {
        let mut pads = pads.to_vec();
        let split = self.bindings.pad_split;
        for (_, pad) in &mut pads {
            if split != Pad::Back || !is_chord(pad) {
                pad.release(split);
            }
        }
        pads
    }

    pub fn apply(&mut self, control: Control, now: Instant, date: SystemTime) {
        match control {
            Control::Split => {
                let bounce = |last| now.saturating_duration_since(last) < DOUBLE_PRESS;
                if self.last_split.is_some_and(bounce) {
                    return;
                }
                self.last_split = Some(now);
                let running = self.timer.phase() == Phase::Running;
                self.timer.split(now, date);
                if running && self.timer.phase() == Phase::Finished {
                    self.keep(now);
                }
            }
            Control::Undo => {
                if self.take_back() {
                    self.timer.undo();
                }
            }
            Control::Skip => self.timer.skip(),
            Control::Reset => self.end(now),
        }
    }

    /// Writes the Run that just finished at once, so a crash can't lose it. The timer keeps it
    /// until it is reset. When this fails, [`LiveRun::end`] tries again.
    fn keep(&mut self, now: Instant) {
        let Some(run) = self.timer.clone().reset(now) else {
            return;
        };
        let written = fs::read(&self.path)
            .map_err(Into::into)
            .and_then(|before| files::record(&self.path, &run).map(|category| (before, category)));
        match written {
            Ok((before, category)) => {
                let after = category.to_lss().into_bytes();
                self.kept = Some(Kept { before, after });
            }
            Err(e) => eprintln!("panthalassa: can't write the Run to {}: {e}", self.path.display()),
        }
        self.failed = self.kept.is_none();
    }

    /// Takes a finished Run out of the file again, as it is going on. Returns whether the Run on
    /// the timer isn't in the file now: when something else changed the file since, or it can't be
    /// written, the Run stays in it, and stays finished.
    fn take_back(&mut self) -> bool {
        let Some(kept) = &self.kept else { return true };
        let same = fs::read(&self.path).is_ok_and(|now| now == kept.after);
        if !same || files::write(&self.path, &kept.before).is_err() {
            eprintln!("panthalassa: can't take the Run out of {}", self.path.display());
            return false;
        }
        self.kept = None;
        true
    }

    /// Ends the Run on the timer, if one is going: writes it to the Category's file, unless it is
    /// there already, and gets ready for the next one.
    pub fn end(&mut self, now: Instant) {
        self.last_split = None;
        let Some(run) = self.timer.reset(now) else { return };
        if self.kept.take().is_none() {
            let recorded = files::record(&self.path, &run);
            self.failed = recorded.is_err();
            if let Err(e) = recorded {
                eprintln!("panthalassa: can't write the Run to {}: {e}", self.path.display());
            }
        }
        // Without a readable file the timer goes on with the Splits it has.
        if let Ok(category) = files::load(&self.path)
            && let Some(timer) = Timer::new(&category, self.timer.comparison)
        {
            self.timer = timer;
            self.category = category.name().to_owned();
            self.attempts = category.attempt_count();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::TimeSpan;
    use super::*;
    use std::time::UNIX_EPOCH;

    struct Bench {
        _root: tempfile::TempDir,
        path: PathBuf,
        run: LiveRun,
        zero: Instant,
    }

    impl Bench {
        fn new() -> Bench {
            let root = tempfile::tempdir().unwrap();
            let path = files::create(root.path(), "Alpha", "Any%", &["One", "Two", "End"]).unwrap();
            let mut run = LiveRun::new(path.clone()).unwrap();
            let zero = Instant::now();
            run.poll(&[], |_| false, zero, UNIX_EPOCH);
            Bench {
                _root: root,
                path,
                run,
                zero,
            }
        }

        fn at(&self, millis: u64) -> Instant {
            self.zero + Duration::from_millis(millis)
        }

        /// Presses `key` at `millis` and lets it go.
        fn key(&mut self, key: Scancode, millis: u64) {
            let now = self.at(millis);
            self.run.poll(&[], |k| k == key, now, UNIX_EPOCH);
            self.run.poll(&[], |k| k == key, now, UNIX_EPOCH); // Held: only one press.
            self.run.poll(&[], |_| false, now, UNIX_EPOCH);
        }

        fn times(&self) -> Vec<Option<TimeSpan>> {
            self.run.timer.rows().iter().map(|row| row.time).collect()
        }

        /// The attempts in the file, and its Personal Best in milliseconds.
        fn file(&self) -> (u32, Option<TimeSpan>) {
            let category = files::load(&self.path).unwrap();
            (category.attempt_count(), category.personal_best())
        }
    }

    const fn ms(millis: i64) -> Option<TimeSpan> {
        Some(TimeSpan::from_millis(millis))
    }

    #[test]
    fn the_numpad_splits_undoes_skips_and_resets() {
        let mut bench = Bench::new();
        bench.key(Scancode::Kp1, 0);
        bench.key(Scancode::Kp1, 1000);
        assert_eq!(bench.times(), [ms(1000), None, None]);
        bench.key(Scancode::Kp8, 1500);
        assert_eq!(bench.times(), [None; 3]);
        bench.key(Scancode::Kp2, 2000);
        bench.key(Scancode::Kp1, 3000);
        assert_eq!(bench.times(), [None, ms(3000), None]);
        assert_eq!(bench.file(), (0, None));
        bench.key(Scancode::Kp3, 4000);
        assert_eq!((bench.run.timer.phase(), bench.run.attempt()), (Phase::Ready, 2));
        bench.key(Scancode::Kp3, 5000); // Nothing to reset.
        assert_eq!(bench.file(), (1, None));
    }

    #[test]
    fn the_controllers_split_button_splits_and_is_kept_from_the_game() {
        let mut bench = Bench::new();
        let mut pad = PadState::default();
        pad.press(Pad::Misc1);
        pad.press(Pad::South);
        for (pads, millis) in [(vec![(1, pad)], 0), (vec![], 500), (vec![(1, pad)], 1000)] {
            let now = bench.at(millis);
            bench.run.poll(&pads, |_| false, now, UNIX_EPOCH);
        }
        assert_eq!(bench.times()[0], ms(1000));
        let seen = bench.run.for_game(&[(1, pad)])[0].1;
        assert!(seen.is_pressed(Pad::South) && !seen.is_pressed(Pad::Misc1));
    }

    #[test]
    fn a_control_that_would_do_nothing_says_so() {
        use Control::{Reset, Skip, Split, Undo};
        let mut bench = Bench::new();
        let can = |bench: &Bench| [Split, Undo, Skip, Reset].map(|control| bench.run.can(control));
        assert_eq!(can(&bench), [true, false, false, false], "ready");
        bench.key(Scancode::Kp1, 0);
        assert_eq!(can(&bench), [true, false, true, true], "on the first Split");
        bench.key(Scancode::Kp2, 500);
        bench.key(Scancode::Kp1, 1000);
        assert_eq!(can(&bench), [true, true, false, true], "on the last Split");
        bench.key(Scancode::Kp1, 2000);
        assert_eq!(can(&bench), [false, true, false, true], "finished");
        bench.key(Scancode::Kp3, 3000);
        assert_eq!(can(&bench), [true, false, false, false], "reset");
    }

    #[test]
    fn the_keys_are_named_as_on_the_keyboard() {
        let bench = Bench::new();
        assert_eq!(bench.run.key_label(Control::Split), "Numpad 1");
        assert_eq!(bench.run.key_label(Control::Undo), "Numpad 8");
    }

    #[test]
    fn a_changed_key_and_button_split_and_the_old_ones_no_longer_do() {
        let root = tempfile::tempdir().unwrap();
        let library = || crate::library::db::Library::open_in(root.path()).unwrap();
        let mut bindings = Bindings::default();
        bindings.set_key(Control::Split, Scancode::P).unwrap();
        bindings.set_pad_split(Pad::Back).unwrap();
        library().set_speedrun_controls(&bindings).unwrap();

        let mut bench = Bench::new();
        assert_eq!(bench.run.pad_split_label(), "Capture");
        let saved = library().speedrun_controls().unwrap();
        bench.run = bench.run.with_bindings(saved, ButtonStyle::Xbox);
        assert_eq!(bench.run.key_label(Control::Split), "P");
        assert_eq!(bench.run.pad_split_label(), "View");
        let press = |bench: &mut Bench, button, millis| {
            let mut pad = PadState::default();
            pad.press(button);
            let now = bench.at(millis);
            bench.run.poll(&[(0, pad)], |_| false, now, UNIX_EPOCH);
            bench.run.poll(&[], |_| false, now, UNIX_EPOCH);
        };
        bench.key(Scancode::Kp1, 0);
        press(&mut bench, Pad::Misc1, 500);
        assert_eq!(bench.run.timer.phase(), Phase::Ready);
        bench.key(Scancode::P, 1000);
        press(&mut bench, Pad::Back, 2000);
        assert_eq!(bench.times(), [ms(1000), None, None]);

        let mut pad = PadState::default();
        pad.press(Pad::Back);
        pad.press(Pad::Misc1);
        let seen = bench.run.for_game(&[(0, pad)])[0].1;
        assert!(!seen.is_pressed(Pad::Back) && seen.is_pressed(Pad::Misc1));
        pad.press(Pad::Start);
        assert!(is_chord(&bench.run.for_game(&[(0, pad)])[0].1), "still pauses");
    }

    #[test]
    fn a_split_button_other_than_select_is_kept_from_the_game_while_select_and_start_are_held() {
        let mut bench = Bench::new();
        let mut pad = PadState::default();
        for button in [Pad::Back, Pad::Start, Pad::LeftShoulder] {
            pad.press(button);
        }
        for (split, reaches_the_game) in [(Pad::LeftShoulder, false), (Pad::Back, true)] {
            bench.run.bindings.set_pad_split(split).unwrap();
            let seen = bench.run.for_game(&[(0, pad)])[0].1;
            assert_eq!(seen.is_pressed(Pad::LeftShoulder), reaches_the_game);
            assert!(is_chord(&seen), "still pauses");
        }
    }

    #[test]
    fn a_control_held_as_the_game_starts_and_a_bouncing_split_do_nothing() {
        let mut bench = Bench::new();
        bench.run.held = None;
        bench.key(Scancode::Kp1, 0);
        assert_eq!(bench.run.timer.phase(), Phase::Ready);
        bench.key(Scancode::Kp1, 1000);
        bench.key(Scancode::Kp1, 1299);
        assert_eq!(bench.times()[0], None);
        bench.key(Scancode::Kp1, 1300);
        assert_eq!(bench.times()[0], ms(300));
    }

    /// FR-RUN-14: beside an emulator, or while Panthalassa's window is minimised, presses come as events.
    #[test]
    fn events_split_at_their_own_time_and_a_press_still_held_afterwards_isnt_one_more() {
        let mut bench = Bench::new();
        bench.run.bindings.set_key(Control::Undo, Scancode::U).unwrap();
        let key = |key, repeat| Event::KeyDown {
            timestamp: 0,
            window_id: 1,
            keycode: None,
            scancode: Some(key),
            keymod: sdl3::keyboard::Mod::NOMOD,
            repeat,
            which: 0,
            raw: 0,
        };
        let button = |button| Event::GamepadButtonDown {
            timestamp: 0,
            which: sdl3::sys::joystick::SDL_JoystickID(1).into(),
            button,
        };
        for (event, millis) in [
            (button(Pad::South), 0),
            (button(Pad::Misc1), 100),
            (button(Pad::Misc1), 1100),
            (key(Scancode::Kp1, true), 1500),
            (key(Scancode::A, false), 1600),
            (key(Scancode::Kp1, false), 2100),
        ] {
            bench.run.event(&event, bench.at(millis), UNIX_EPOCH);
        }
        assert_eq!(bench.times(), [ms(1000), ms(2000), None]);

        bench
            .run
            .event(&key(Scancode::U, false), bench.at(2200), UNIX_EPOCH);
        bench.run.note_held(&[], |k| k == Scancode::U);
        bench
            .run
            .poll(&[], |k| k == Scancode::U, bench.at(2300), UNIX_EPOCH);
        assert_eq!(bench.times(), [ms(1000), None, None], "one Undo split");
        bench.key(Scancode::Kp1, 3100);
        assert_eq!(bench.times(), [ms(1000), ms(3000), None]);
    }

    fn finish(bench: &mut Bench) {
        for millis in [0, 1000, 2000, 3000] {
            bench.key(Scancode::Kp1, millis);
        }
    }

    #[test]
    fn a_finished_run_is_in_the_file_at_once_and_only_once() {
        let mut bench = Bench::new();
        finish(&mut bench);
        assert_eq!(bench.file(), (1, ms(3000)));
        assert_eq!(bench.run.attempt(), 1, "still on the timer");
        bench.run.end(bench.at(9000));
        bench.run.end(bench.at(9000));
        assert_eq!(bench.file(), (1, ms(3000)));
        assert_eq!(bench.run.timer.personal_best(), ms(3000));
    }

    #[test]
    fn undoing_the_last_split_takes_the_run_out_of_the_file() {
        let mut bench = Bench::new();
        let untouched = fs::read(&bench.path).unwrap();
        finish(&mut bench);
        bench.key(Scancode::Kp8, 3500);
        assert_eq!(fs::read(&bench.path).unwrap(), untouched);
        bench.key(Scancode::Kp1, 4000);
        assert_eq!(bench.file(), (1, ms(4000)));
    }

    #[test]
    fn a_finished_run_stays_when_its_file_changed_since() {
        let mut bench = Bench::new();
        finish(&mut bench);
        let mut category = files::load(&bench.path).unwrap();
        category.rename("100%");
        files::save(&bench.path, &category).unwrap();
        bench.key(Scancode::Kp8, 3500);
        assert_eq!(bench.run.timer.phase(), Phase::Finished);
        bench.run.end(bench.at(4000));
        assert_eq!((bench.file(), bench.run.category()), ((1, ms(3000)), "100%"));
    }

    #[test]
    fn a_run_that_cannot_be_written_says_so_until_one_can() {
        let mut bench = Bench::new();
        let file = fs::read(&bench.path).unwrap();
        fs::remove_file(&bench.path).unwrap();
        finish(&mut bench);
        assert!(bench.run.failed());
        fs::write(&bench.path, file).unwrap();
        bench.key(Scancode::Kp3, 4000);
        assert!(!bench.run.failed());
        assert_eq!(bench.file(), (1, ms(3000)));
    }
}
