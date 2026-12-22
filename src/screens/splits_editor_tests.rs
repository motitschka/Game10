use super::*;
use crate::library::FoundGame;
use crate::library::db::SortOrder;
use crate::screens::Stub;
use crate::speedrun::{Run, TimeSpan};
use crate::ui::input::TextInput;
use crate::ui::nav::{Hits, Nav};
use crate::ui::text_entry::Key;
use std::fs;
use std::path::Path;
use std::time::{Duration, UNIX_EPOCH};

/// The app's Nav with the editor open over the tabs, on a file in a temporary folder.
struct World {
    dir: tempfile::TempDir,
    ctx: Ctx,
    nav: Nav,
    list: Rc<RefCell<List>>,
    done: Outbox,
    path: PathBuf,
}

/// A Category with these Splits, and two finished Runs that reached every one when `runs`.
fn world(splits: &[&str], runs: bool) -> World {
    let dir = tempfile::tempdir().unwrap();
    let mut ctx = Ctx::empty();
    ctx.games_root = dir.path().to_path_buf();
    let found = FoundGame {
        system: "snes",
        rel_path: "snes/Alpha.sfc".into(),
        title: "Alpha".into(),
    };
    ctx.library.sync_system("snes", &[found], 0).unwrap();
    let game = ctx.library.system_games("snes", SortOrder::AZ).unwrap().remove(0);
    let folder = dir.path().join("splits/snes/Alpha");
    let path = files::create(&folder, "Alpha", "Any%", splits).unwrap();
    if runs {
        for step in [20, 10] {
            record(&path, splits.len(), step);
        }
    }
    let done = Outbox::default();
    let editor = SplitsEditor::open(game, "Any%".into(), path.clone(), done.clone()).unwrap();
    let list = editor.list.clone();
    let tab = |title| Box::new(Stub::new(title)) as Box<dyn Screen>;
    let mut nav = Nav::with_tabs(vec![("Home", tab("Home")), ("Consoles", tab("Consoles"))]);
    nav.push(Box::new(editor));
    World {
        dir,
        ctx,
        nav,
        list,
        done,
        path,
    }
}

fn record(path: &Path, splits: usize, step: i64) {
    let run = Run {
        started: UNIX_EPOCH + Duration::from_secs(1_760_000_000),
        ended: UNIX_EPOCH + Duration::from_secs(1_760_001_000),
        splits: (1..=splits as i64)
            .map(|i| Some(TimeSpan::from_millis(i * step * 1000)))
            .collect(),
    };
    files::record(path, &run).unwrap();
}

impl World {
    fn send(&mut self, input: Input, hits: &Hits) {
        self.nav.handle(input, hits, &mut self.ctx);
        self.nav.tick(&mut self.ctx);
    }

    fn act(&mut self, actions: &[Action]) {
        for &action in actions {
            self.send(Input::Action(action), &Hits::default());
        }
    }

    fn click(&mut self, r: Rect) {
        let (x, y) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        self.send(Input::Pointer(Pointer::Click { x, y }), &Hits::default());
    }

    /// A click on the hint for `action`, which the screen has to show.
    fn click_hint(&mut self, action: Action) {
        let hints = self.nav.top().hints();
        assert!(hints.iter().any(|hint| hint.actions[0] == action), "{hints:?}");
        let hits = Hits {
            hints: vec![(Rect::new(0.0, 0.0, 10.0, 10.0), action)],
            ..Hits::default()
        };
        self.send(Input::Pointer(Pointer::Click { x: 5.0, y: 5.0 }), &hits);
    }

    fn type_text(&mut self, text: &str) {
        for ch in text.chars() {
            self.send(Input::Text(TextInput::Char(ch)), &Hits::default());
        }
    }

    fn erase(&mut self, n: usize) {
        for _ in 0..n {
            self.send(Input::Text(TextInput::Backspace), &Hits::default());
        }
    }

    /// Holds Confirm on a dialog until it acts.
    fn hold(&mut self) {
        self.nav.tick(&mut self.ctx);
        self.ctx.confirm_held = true;
        self.nav.tick(&mut self.ctx);
        self.ctx.ticks += crate::screens::confirm::HOLD_MS;
        self.nav.tick(&mut self.ctx);
        self.ctx.confirm_held = false;
        self.nav.tick(&mut self.ctx);
    }

    fn top(&mut self) -> String {
        self.nav.top().title().to_owned()
    }

    fn selected(&self) -> usize {
        self.list.borrow().selected
    }

    /// The Splits in the file, which the list has to show too.
    fn names(&self) -> Vec<String> {
        let category = files::load(&self.path).unwrap();
        assert_eq!(category.splits(), self.list.borrow().category.splits());
        category.splits().iter().map(|split| split.name.clone()).collect()
    }

    /// Every finished Run is still in the file, with its time.
    fn assert_runs_kept(&self) {
        let category = files::load(&self.path).unwrap();
        let times: Vec<_> = category
            .finished_runs()
            .iter()
            .map(|run| run.time.to_string())
            .collect();
        assert_eq!(times, ["30.00", "1:00.00"]);
        assert_eq!(category.attempt_count(), 2);
    }
}

const ABC: [&str; 3] = ["a", "b", "c"];

#[test]
fn a_controller_alone_adds_renames_moves_and_removes_a_split() {
    let mut w = world(&ABC, true);
    // X adds below the selected Split: the first letter, q, then Start.
    w.act(&[Action::Sort, Action::Confirm, Action::Start]);
    assert_eq!((w.names(), w.selected()), (strings(&["a", "q", "b", "c"]), 1));
    let list = w.list.clone();
    let new = list.borrow().category.splits()[1].clone();
    assert!(!new.has_times() && new.personal_best.is_none() && new.best_segment.is_none());
    w.assert_runs_kept();

    // Confirm renames: Backspace is Y in the field.
    w.act(&[
        Action::Down,
        Action::Confirm,
        Action::Options,
        Action::Confirm,
        Action::Start,
    ]);
    assert_eq!(w.names(), ["a", "q", "q", "c"]);
    assert!(
        list.borrow().category.splits()[2].has_times(),
        "a rename keeps times"
    );
    w.assert_runs_kept();

    // The shoulder buttons move it instead of switching tabs, and stop at the ends.
    w.act(&[Action::NextTab]);
    assert_eq!((w.names(), w.selected()), (strings(&["a", "q", "c", "q"]), 3));
    w.act(&[Action::NextTab, Action::PrevTab, Action::PrevTab, Action::PrevTab]);
    assert_eq!((w.names(), w.selected()), (strings(&["q", "a", "q", "c"]), 0));
    w.act(&[Action::PrevTab]);
    assert_eq!((w.selected(), w.nav.active_tab(), w.nav.depth()), (0, 0, 2));
    w.assert_runs_kept();

    // Y removes; this one has times, so it asks and a tap isn't enough.
    w.act(&[Action::Options]);
    assert_eq!(w.top(), "Remove “q”?");
    w.act(&[Action::Confirm]);
    assert_eq!(w.names().len(), 4);
    w.hold();
    assert_eq!((w.names(), w.selected()), (strings(&["a", "q", "c"]), 0));
    w.assert_runs_kept();
    // The new one has none, so it goes at once.
    w.act(&[Action::Down, Action::Options]);
    assert_eq!((w.names(), w.top()), (strings(&["a", "c"]), "Edit splits".into()));
    w.assert_runs_kept();

    // The Add split row adds at the end.
    w.act(&[Action::Down, Action::Down, Action::Confirm, Action::Start]);
    assert_eq!((w.names(), w.selected()), (strings(&["a", "c", "Split 3"]), 2));
    w.assert_runs_kept();
    assert_eq!(
        w.done.borrow().as_ref().unwrap().path,
        w.path,
        "the page reads it"
    );
    w.act(&[Action::Back]);
    assert_eq!(w.nav.depth(), 1);
}

fn strings(names: &[&str]) -> Vec<String> {
    names.iter().map(|&name| name.to_owned()).collect()
}

/// With what a mouse can click: the rows, the arrows where they are drawn, the on-screen keyboard,
/// a dialog's button and the hint bar.
#[test]
fn a_mouse_alone_adds_renames_moves_and_removes_a_split() {
    use crate::ui::gfx::tests::offscreen_canvas;
    use crate::ui::text::Fonts;

    let mut w = world(&ABC, true);
    w.click(row_rect(1));
    assert_eq!(
        (w.selected(), w.top()),
        (1, "Edit splits".into()),
        "selected first"
    );
    w.click(row_rect(1));
    assert_eq!(w.top(), "Rename");
    w.act(&[Action::Back]);
    let game = w
        .ctx
        .library
        .system_games("snes", SortOrder::AZ)
        .unwrap()
        .remove(0);
    let mut editor = SplitsEditor::open(game, "Any%".into(), w.path.clone(), w.done.clone()).unwrap();
    editor.list = w.list.clone();
    let type_key = |mut dialog: NameSplit, ctx: &mut Ctx| {
        for key in [Key::Char('x'), Key::Done] {
            let input = dialog.entry.click_on(key);
            dialog.handle(input, ctx);
        }
    };
    type_key(editor.rename(1), &mut w.ctx);
    assert_eq!(w.names(), ["a", "bx", "c"]);
    w.click(row_rect(3));
    assert_eq!((w.selected(), w.top()), (3, "Add split".into()));
    w.act(&[Action::Back]);
    type_key(editor.add(3), &mut w.ctx);
    assert_eq!((w.names(), w.selected()), (strings(&["a", "bx", "c", "x"]), 3));
    w.click(row_rect(0));
    w.click_hint(Action::Sort);
    assert_eq!(w.top(), "Add split");
    w.act(&[Action::Back]);

    // The arrows beside the selected Split, where they are drawn, and the hints.
    w.click(row_rect(1));
    {
        let _serial = crate::libretro::tests::serial();
        let (_sdl, canvas) = offscreen_canvas(1920, 1080);
        let creator = canvas.texture_creator();
        let mut gfx = Gfx::new(canvas, &creator, Fonts::new().unwrap());
        w.nav.top().draw(&mut gfx, &w.ctx);
        editor.draw(&mut gfx, &w.ctx);
    }
    let arrow = |action| editor.arrows.iter().find(|(_, a)| *a == action).unwrap().0;
    w.click(arrow(Action::PrevTab));
    assert_eq!((w.names(), w.selected()), (strings(&["bx", "a", "c", "x"]), 0));
    w.click(row_rect(1));
    w.click(arrow(Action::NextTab));
    assert_eq!(w.names(), ["bx", "c", "a", "x"]);
    w.click_hint(Action::PrevTab);
    w.click_hint(Action::NextTab);
    assert_eq!((w.names(), w.selected()), (strings(&["bx", "c", "a", "x"]), 2));
    w.assert_runs_kept();

    w.click_hint(Action::Options);
    assert_eq!(w.top(), "Remove “a”?");
    w.act(&[Action::Back]);
    let mut dialog = editor.confirm_remove(2, String::new());
    let yes = dialog.click_on_yes();
    dialog.handle(yes, &mut w.ctx);
    assert_eq!(w.names(), ["bx", "c", "x"]);
    w.assert_runs_kept();
    // The mouse's Back button drops the screen without asking it; everything is saved.
    w.send(Input::Pointer(Pointer::Back), &Hits::default());
    assert_eq!((w.nav.depth(), w.names().len()), (1, 3));
}

/// The keys as `ui/input.rs` maps them: S adds, F removes, Q and E move, and Enter ends a name.
#[test]
fn a_keyboard_alone_adds_renames_moves_and_removes_a_split() {
    use crate::ui::input::{key_action, text_key};
    use sdl3::keyboard::Keycode;

    let mut w = world(&ABC, true);
    let key = |w: &mut World, key| w.act(&[key_action(key, false).unwrap()]);
    let enter = |w: &mut World| w.send(text_key(Keycode::Return).unwrap(), &Hits::default());
    key(&mut w, Keycode::S);
    // Characters XML escapes, and spaces at the ends, come back from the file the same.
    w.type_text(" Fünf & <b> \"x\" ");
    enter(&mut w);
    assert_eq!(w.names(), ["a", "Fünf & <b> \"x\"", "b", "c"]);
    key(&mut w, Keycode::Down);
    key(&mut w, Keycode::Return);
    w.erase(1);
    w.type_text("Boss");
    enter(&mut w);
    key(&mut w, Keycode::E);
    assert_eq!(w.names(), ["a", "Fünf & <b> \"x\"", "c", "Boss"]);
    key(&mut w, Keycode::Q);
    key(&mut w, Keycode::Up);
    key(&mut w, Keycode::F);
    assert_eq!(w.names(), ["a", "Boss", "c"]);
    w.assert_runs_kept();
    key(&mut w, Keycode::Escape);
    assert_eq!(w.nav.depth(), 1);
}

#[test]
fn the_last_split_stays() {
    let mut w = world(&["a", "b"], false);
    w.act(&[Action::Options]);
    assert_eq!(w.names(), ["b"]);
    w.act(&[Action::Options]);
    assert_eq!(w.top(), "The last Split can't be removed");
    w.act(&[Action::Confirm]);
    assert_eq!((w.names(), w.top()), (strings(&["b"]), "Edit splits".into()));
}

/// A folder where the temporary file goes makes every save fail.
#[test]
fn a_change_that_cant_be_saved_is_told_and_a_typed_name_is_kept() {
    let mut w = world(&ABC, true);
    let block = crate::session::saves::tmp_path(&w.path);
    fs::create_dir(&block).unwrap();
    w.act(&[Action::NextTab]);
    assert_eq!(w.top(), "That didn't work");
    w.act(&[Action::Confirm]);
    assert_eq!((w.names(), w.selected()), (strings(&ABC), 0));

    w.act(&[Action::Options]);
    w.hold();
    assert_eq!(w.top(), "That didn't work", "also after the question");
    w.act(&[Action::Confirm]);
    assert_eq!(w.names(), ABC);

    w.act(&[Action::Sort]);
    w.type_text("Boss");
    w.act(&[Action::Start]);
    assert_eq!(w.top(), "That didn't work");
    w.act(&[Action::Confirm]);
    assert_eq!((w.names(), w.top()), (strings(&ABC), "Add split".into()));
    // The name is still in the field, so saving again is enough once it works.
    fs::remove_dir(&block).unwrap();
    w.act(&[Action::Start]);
    assert_eq!(w.names(), ["a", "Boss", "b", "c"]);
    w.assert_runs_kept();
}

#[test]
fn splits_changed_by_another_program_are_not_overwritten() {
    let mut w = world(&ABC, true);
    let change = |w: &World, at: usize| {
        let mut category = files::load(&w.path).unwrap();
        category.remove_split(at).unwrap();
        files::save(&w.path, &category).unwrap();
        fs::read(&w.path).unwrap()
    };
    w.act(&[Action::Down, Action::Down]);
    let theirs = change(&w, 0);
    w.act(&[Action::PrevTab]);
    assert_eq!(w.top(), "The Splits changed meanwhile");
    assert_eq!(fs::read(&w.path).unwrap(), theirs);
    w.act(&[Action::Confirm]);
    assert_eq!(
        (w.names(), w.selected()),
        (strings(&["b", "c"]), 2),
        "the list follows"
    );

    // While a name is typed: its dialog goes too, as the Split it was for may be gone.
    w.act(&[Action::Up, Action::Confirm]);
    let theirs = change(&w, 0);
    w.act(&[Action::Start]);
    assert_eq!(w.top(), "The Splits changed meanwhile");
    w.act(&[Action::Confirm]);
    assert_eq!((w.names(), w.top()), (strings(&["c"]), "Edit splits".into()));
    assert_eq!(fs::read(&w.path).unwrap(), theirs);

    // Gone altogether: told, and not made again.
    fs::remove_file(&w.path).unwrap();
    w.act(&[Action::Sort, Action::Start]);
    assert_eq!(w.top(), "That didn't work");
    assert!(!w.path.exists());
}

#[test]
fn a_change_outside_the_splits_is_kept() {
    let mut w = world(&ABC, true);
    let mut category = files::load(&w.path).unwrap();
    category.rename("Any% new");
    files::save(&w.path, &category).unwrap();
    w.act(&[Action::NextTab]);
    assert_eq!(w.names(), ["b", "a", "c"]);
    assert_eq!(files::load(&w.path).unwrap().name(), "Any% new");
}

#[test]
fn a_long_list_scrolls_with_the_selection_and_the_wheel() {
    let names: Vec<String> = (1..=20).map(|i| format!("Split {i}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut w = world(&names, false);
    let rows = split_rows();
    assert_eq!(rows, 8, "as in the mockup");
    assert_eq!(crate::ui::with_h(1200.0, split_rows), 10);
    w.act(&[Action::Down; 25]);
    let place = |w: &World| (w.list.borrow().selected, w.list.borrow().top);
    assert_eq!(place(&w), (20, 20 - rows), "on Add split");
    w.act(&[Action::Up; 12]);
    assert_eq!(place(&w), (8, 8));
    // A Split moved past the end of the view stays in it.
    w.act(&[Action::NextTab; 9]);
    assert_eq!(place(&w), (17, 18 - rows));
    // The wheel leaves the selection, and a click selects what shows there.
    w.send(Input::Pointer(Pointer::Wheel { dy: 30.0 }), &Hits::default());
    assert_eq!(place(&w), (17, 0));
    w.click(row_rect(2));
    assert_eq!(place(&w), (2, 0));
    w.click(row_rect(rows));
    assert_eq!((place(&w), w.top()), ((20, 20 - rows), "Add split".into()));
    assert!(w.dir.path().exists());
}

/// Remove on a Split scrolled out of view only shows it, so none goes unseen.
#[test]
fn a_split_out_of_view_is_shown_before_it_is_removed() {
    let names: Vec<String> = (1..=20).map(|i| format!("Split {i}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut w = world(&names, false);
    for (dy, top) in [(-30.0, 0), (30.0, 12 - split_rows())] {
        w.list.borrow_mut().select(if top == 0 { 0 } else { 11 });
        w.send(Input::Pointer(Pointer::Wheel { dy }), &Hits::default());
        assert_ne!(w.list.borrow().top, top);
        w.act(&[Action::Options]);
        assert_eq!((w.list.borrow().len(), w.list.borrow().top), (20, top));
    }
    w.act(&[Action::Options]);
    assert_eq!(w.list.borrow().len(), 19);
    assert_eq!(w.list.borrow().category.splits()[11].name, "Split 13");
}
