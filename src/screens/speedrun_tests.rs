use super::*;
use crate::cores;
use crate::emulators::Emulators;
use crate::library::FoundGame;
use crate::library::db::SortOrder;
use crate::speedrun::Run;
use crate::ui::input::TextInput;
use crate::ui::text_entry::Key;
use std::time::Duration;

/// A temporary Games Root with one Game, and its page.
fn world() -> (tempfile::TempDir, Ctx, SpeedrunPage) {
    let dir = tempfile::tempdir().unwrap();
    let mut ctx = Ctx::empty();
    ctx.games_root = dir.path().join("Games");
    let found = FoundGame {
        system: "snes",
        rel_path: "snes/Alpha.sfc".into(),
        title: "Alpha".into(),
    };
    ctx.library.sync_system("snes", &[found], 0).unwrap();
    let game = ctx.library.system_games("snes", SortOrder::AZ).unwrap().remove(0);
    let page = SpeedrunPage::new(game, &ctx);
    (dir, ctx, page)
}

fn act(screen: &mut dyn Screen, ctx: &mut Ctx, action: Action) -> Transition {
    screen.handle(Input::Action(action), ctx)
}

fn pushed(transition: Transition) -> Box<dyn Screen> {
    match transition {
        Transition::Push(screen) => screen,
        _ => panic!("expected a dialog"),
    }
}

fn names(page: &SpeedrunPage) -> Vec<&str> {
    page.entries.iter().map(|entry| entry.name.as_str()).collect()
}

fn make(page: &SpeedrunPage, name: &str) -> PathBuf {
    files::create(&page.folder, "Alpha", name, &["Finish"]).unwrap()
}

/// The next check of the folder.
fn check(page: &mut SpeedrunPage, ctx: &mut Ctx) {
    ctx.ticks += CHECK_MS;
    assert!(matches!(page.tick(ctx), Transition::None));
}

fn click(r: Rect) -> Input {
    Input::Pointer(Pointer::Click {
        x: r.x + 10.0,
        y: r.y + 10.0,
    })
}

fn button(page: &SpeedrunPage, button: Button) -> Rect {
    let rects = page.button_rects();
    rects.iter().find(|(_, b)| *b == button).unwrap().0
}

#[test]
fn a_controller_alone_adds_renames_and_deletes_a_category() {
    let (_dir, mut ctx, mut page) = world();
    assert_eq!(page.focus, Focus::Button(Button::New), "nothing else to focus");
    let mut dialog = pushed(act(&mut page, &mut ctx, Action::Confirm));
    assert!(dialog.is_modal() && dialog.text_input());
    // The first letter, q, then Start.
    act(&mut *dialog, &mut ctx, Action::Confirm);
    assert!(matches!(
        act(&mut *dialog, &mut ctx, Action::Start),
        Transition::Pop
    ));
    page.tick(&mut ctx);
    assert_eq!(names(&page), ["q"]);
    let splits = &page.detail().unwrap().splits;
    assert_eq!((splits.len(), splits[0].name.as_str()), (1, FIRST_SPLIT));

    // Y works from anywhere; an empty name is Any%, and the new Category is selected.
    page.focus = Focus::List;
    let mut dialog = pushed(act(&mut page, &mut ctx, Action::Options));
    act(&mut *dialog, &mut ctx, Action::Start);
    page.tick(&mut ctx);
    assert_eq!(names(&page), ["Any%", "q"]);
    assert_eq!(page.selected, 0);

    act(&mut page, &mut ctx, Action::Down);
    assert_eq!(page.selected, 1);
    for dir in [
        Action::Up,
        Action::Up,
        Action::Right,
        Action::Right,
        Action::Right,
    ] {
        act(&mut page, &mut ctx, dir);
    }
    assert_eq!((page.focus, page.selected), (Focus::Button(Button::Rename), 0));
    let mut dialog = pushed(act(&mut page, &mut ctx, Action::Confirm));
    act(&mut *dialog, &mut ctx, Action::Options); // Backspace
    act(&mut *dialog, &mut ctx, Action::Confirm);
    act(&mut *dialog, &mut ctx, Action::Start);
    page.tick(&mut ctx);
    assert_eq!(names(&page), ["Anyq", "q"]);

    act(&mut page, &mut ctx, Action::Right);
    let mut dialog = pushed(act(&mut page, &mut ctx, Action::Confirm));
    assert_eq!(dialog.title(), "Delete “Anyq”?");
    act(&mut *dialog, &mut ctx, Action::Confirm);
    page.tick(&mut ctx);
    assert_eq!(names(&page).len(), 2, "a tap doesn't delete");
    dialog.tick(&mut ctx);
    ctx.confirm_held = true;
    dialog.tick(&mut ctx);
    ctx.ticks += super::super::confirm::HOLD_MS;
    assert!(matches!(dialog.tick(&mut ctx), Transition::Pop));
    page.tick(&mut ctx);
    assert_eq!(names(&page), ["q"]);
    assert_eq!(files::list(&page.folder).unwrap().len(), 1);
    assert!(matches!(act(&mut page, &mut ctx, Action::Back), Transition::Pop));
}

#[test]
fn a_mouse_alone_adds_renames_selects_and_deletes_a_category() {
    let (_dir, mut ctx, mut page) = world();
    let type_key = |dialog: &mut NameCategory, ctx: &mut Ctx, key| {
        let input = dialog.entry.click_on(key);
        dialog.handle(input, ctx)
    };
    let new = button(&page, Button::New);
    assert!(pushed(page.handle(click(new), &mut ctx)).is_modal());
    for key in ['b', 'a'] {
        let mut dialog = page.new_category(&ctx);
        type_key(&mut dialog, &mut ctx, Key::Char(key));
        assert!(matches!(
            type_key(&mut dialog, &mut ctx, Key::Done),
            Transition::Pop
        ));
        page.tick(&mut ctx);
    }
    assert_eq!(names(&page), ["a", "b"]);

    let row = page.list_rects()[1].0;
    page.handle(click(row), &mut ctx);
    assert_eq!(page.selected, 1);
    let rename = button(&page, Button::Rename);
    assert_eq!(pushed(page.handle(click(rename), &mut ctx)).title(), "Rename");
    let mut dialog = page.rename(&ctx).unwrap();
    type_key(&mut dialog, &mut ctx, Key::Char('c'));
    type_key(&mut dialog, &mut ctx, Key::Done);
    page.tick(&mut ctx);
    assert_eq!(names(&page), ["a", "bc"]);
    assert_eq!(page.selected, 1, "the renamed one stays selected");

    let delete = button(&page, Button::Delete);
    assert_eq!(
        pushed(page.handle(click(delete), &mut ctx)).title(),
        "Delete “bc”?"
    );
    let mut dialog = page.delete().unwrap();
    let yes = dialog.click_on_yes();
    assert!(matches!(dialog.handle(yes, &mut ctx), Transition::Pop));
    page.tick(&mut ctx);
    assert_eq!(names(&page), ["a"]);
}

#[test]
fn a_keyboard_types_a_name_and_cancelling_changes_nothing() {
    let (_dir, mut ctx, mut page) = world();
    let mut dialog = page.new_category(&ctx);
    dialog.handle(Input::Text(TextInput::Char('x')), &mut ctx);
    assert!(matches!(
        act(&mut dialog, &mut ctx, Action::Back),
        Transition::Pop
    ));
    page.tick(&mut ctx);
    assert!(page.entries.is_empty() && !page.folder.exists());
}

#[test]
fn a_file_dropped_into_the_folder_appears_and_one_taken_away_goes() {
    let (_dir, mut ctx, mut page) = world();
    let path = make(&page, "Any%");
    ctx.ticks += CHECK_MS - 1;
    page.tick(&mut ctx);
    assert!(page.entries.is_empty(), "not looked at every frame");
    check(&mut page, &mut ctx);
    assert_eq!(names(&page), ["Any%"]);

    // The selection follows its Category when another sorts before it.
    make(&page, "100%");
    check(&mut page, &mut ctx);
    assert_eq!((names(&page), page.selected), (vec!["100%", "Any%"], 1));
    fs::remove_file(path).unwrap();
    check(&mut page, &mut ctx);
    assert_eq!((names(&page), page.selected), (vec!["100%"], 0));
}

#[test]
fn a_broken_file_shows_its_problem_and_can_only_be_deleted() {
    let (_dir, mut ctx, mut page) = world();
    fs::create_dir_all(&page.folder).unwrap();
    fs::write(page.folder.join("Broken.lss"), "<Run").unwrap();
    check(&mut page, &mut ctx);
    assert_eq!(names(&page), ["Broken"]);
    let problem = page.entries[0].detail.as_ref().unwrap_err();
    assert!(problem.contains("not a valid LiveSplit file"), "{problem}");
    assert_eq!(page.buttons(), [Button::New, Button::Delete]);
    assert!(page.rename(&ctx).is_none());
    let mut dialog = page.delete().unwrap();
    let yes = dialog.click_on_yes();
    dialog.handle(yes, &mut ctx);
    page.tick(&mut ctx);
    assert!(page.entries.is_empty());
}

#[test]
fn a_category_that_cant_be_saved_says_so() {
    let (_dir, mut ctx, mut page) = world();
    let path = make(&page, "Any%");
    check(&mut page, &mut ctx);
    let mut dialog = page.rename(&ctx).unwrap();
    fs::remove_file(path).unwrap();
    act(&mut dialog, &mut ctx, Action::Start);
    assert_eq!(pushed(page.tick(&mut ctx)).title(), "That didn't work");
    assert!(page.entries.is_empty());
}

/// Records Runs of these seconds, a day apart.
fn record(path: &Path, seconds: impl IntoIterator<Item = u64>) {
    for (i, secs) in seconds.into_iter().enumerate() {
        let started = UNIX_EPOCH + Duration::from_secs(1_760_000_000 + 86_400 * i as u64);
        let run = Run {
            started,
            ended: started + Duration::from_secs(secs),
            splits: vec![Some(TimeSpan::from_millis(secs as i64 * 1000))],
        };
        files::record(path, &run).unwrap();
    }
}

#[test]
fn the_history_is_newest_first_with_the_personal_best_marked() {
    let (_dir, mut ctx, mut page) = world();
    record(&make(&page, "Any%"), [90, 70, 80]);
    check(&mut page, &mut ctx);
    let detail = page.detail().unwrap();
    let lines: Vec<_> = detail
        .history
        .iter()
        .map(|run| (run.time.to_string(), run.personal_best))
        .collect();
    let line = |time: &str, best| (time.to_owned(), best);
    assert_eq!(
        lines,
        [
            line("1:20.00", false),
            line("1:10.00", true),
            line("1:30.00", false)
        ]
    );
    let day = |i: u64| day(UNIX_EPOCH + Duration::from_secs(1_760_000_000 + 86_400 * i)).unwrap();
    let dates: Vec<_> = detail.history.iter().map(|run| run.date.clone()).collect();
    assert_eq!(dates, [day(2), day(1), day(0)]);
    assert_eq!(detail.summary(), "Personal Best 1:10.00  ·  3 attempts");
}

#[test]
fn a_long_history_scrolls_with_the_controller_and_the_wheel() {
    let (_dir, mut ctx, mut page) = world();
    record(&make(&page, "Any%"), 60..72);
    check(&mut page, &mut ctx);
    page.focus = Focus::List;
    act(&mut page, &mut ctx, Action::Right);
    assert_eq!(page.focus, Focus::History, "the Splits all show");
    for _ in 0..20 {
        act(&mut page, &mut ctx, Action::Down);
    }
    assert_eq!(page.history_top, 12 - history_rows());
    act(&mut page, &mut ctx, Action::Left);
    assert_eq!(page.focus, Focus::List);
    let (x, y) = (HISTORY_X + 5.0, ROW_Y);
    page.handle(Input::Pointer(Pointer::Move { x, y }), &mut ctx);
    page.handle(Input::Pointer(Pointer::Wheel { dy: 1.0 }), &mut ctx);
    assert_eq!(page.history_top, 11 - history_rows());
}

#[test]
fn the_selected_category_stays_in_view_in_a_long_list() {
    let (_dir, mut ctx, mut page) = world();
    for i in 0..9 {
        make(&page, &format!("Category {i}"));
    }
    check(&mut page, &mut ctx);
    page.focus = Focus::List;
    for _ in 0..12 {
        act(&mut page, &mut ctx, Action::Down);
    }
    assert_eq!((page.selected, page.list_top), (8, 9 - list_rows()));
    for _ in 0..8 {
        act(&mut page, &mut ctx, Action::Up);
    }
    assert_eq!((page.selected, page.list_top), (0, 0));
}

#[test]
fn the_page_leaves_once_its_game_is_hidden() {
    let (_dir, mut ctx, mut page) = world();
    ctx.library.set_hidden(page.game.id, true).unwrap();
    ctx.revision += 1;
    assert!(matches!(page.tick(&mut ctx), Transition::Pop));
}

/// FR-RUN-10, FR-RUN-13: Confirm asks to play the Game as Play does, or says why it can't be played.
#[test]
fn confirm_on_a_category_starts_its_run_or_says_what_play_says() {
    let root = tempfile::tempdir().unwrap();
    let mut ctx = Ctx::empty();
    ctx.games_root = root.path().join("games");
    ctx.data_dir = root.path().join("data");
    let snes = systems::by_id("snes").unwrap();
    let core = cores::installed_path(&ctx.data_dir, cores::for_system(snes).unwrap());
    fs::create_dir_all(core.parent().unwrap()).unwrap();
    fs::write(&core, "").unwrap();
    let mut confirm = |system: &str, rel: &str, installed: bool| {
        ctx.emulators = if installed {
            Emulators::all_installed()
        } else {
            Emulators::from_installed(Vec::<String>::new())
        };
        let game = GameRow {
            id: 1,
            system: system.into(),
            rel_path: rel.into(),
            title: "Alpha".into(),
            search_title: "Alpha".into(),
            date_added: 0,
            last_played: None,
            playtime_secs: 0,
            favorite: false,
            release_date: None,
        };
        let folder = files::folder(&ctx.games_root, system, Path::new(rel));
        let path = files::create(&folder, "Alpha", "Any%", &["End"]).unwrap();
        let mut page = SpeedrunPage::new(game.clone(), &ctx);
        assert!(page.buttons().contains(&Button::Start), "{system}");
        let transition = act(&mut page, &mut ctx, Action::Confirm);
        let play = Play {
            game,
            start: Start::PowerOn,
            run: Some(path),
        };
        (transition, play, ctx.play.take(), ctx.launch.take())
    };

    let (transition, play, embedded, external) = confirm("snes", "snes/Alpha.sfc", true);
    assert!(matches!(transition, Transition::None));
    assert_eq!((embedded, external), (Some(play), None));
    let (transition, play, embedded, external) = confirm("ps3", "ps3/Alpha", true);
    assert!(matches!(transition, Transition::None));
    assert_eq!((embedded, external), (None, Some(play)));

    for (system, rel, installed) in [("ps3", "ps3/Beta", false), ("switch2", "switch2/Alpha.xci", true)] {
        let (transition, play, embedded, external) = confirm(system, rel, installed);
        assert_eq!((embedded, external), (None, None), "{system}: no Run");
        let mut ctx = Ctx::empty();
        ctx.emulators = Emulators::from_installed(Vec::<String>::new());
        let plays = pushed(launch::confirm_game(&play.game, &mut ctx));
        let runs = pushed(transition);
        assert_eq!(runs.title(), plays.title());
        assert_eq!(message(runs), message(plays), "{system}: Play's own message");
    }
}

/// What a message says, read off its picture: a screen gives only its title away.
fn message(mut screen: Box<dyn Screen>) -> Vec<[u8; 3]> {
    use crate::ui::gfx::tests::{Shot, offscreen_canvas};
    use crate::ui::text::Fonts;

    let _serial = crate::libretro::tests::serial();
    let dir = tempfile::tempdir().unwrap();
    let (_sdl, canvas) = offscreen_canvas(960, 540);
    let creator = canvas.texture_creator();
    let mut gfx = Gfx::new(canvas, &creator, Fonts::new().unwrap());
    gfx.clear(SURFACE);
    screen.draw(&mut gfx, &Ctx::empty());
    let shot = Shot::take(&mut gfx, dir.path());
    (0..shot.w * shot.h)
        .map(|i| shot.at(i % shot.w, i / shot.w))
        .collect()
}

#[test]
fn x_opens_the_splits_editor_and_the_page_shows_what_it_changed() {
    let (_dir, mut ctx, mut page) = world();
    assert!(matches!(act(&mut page, &mut ctx, Action::Sort), Transition::None));
    make(&page, "100%");
    let path = make(&page, "Any%");
    check(&mut page, &mut ctx);
    page.select(1);
    let mut editor = pushed(act(&mut page, &mut ctx, Action::Sort));
    assert_eq!(editor.title(), "Edit splits");
    let mut dialog = pushed(act(&mut *editor, &mut ctx, Action::Sort));
    act(&mut *dialog, &mut ctx, Action::Confirm);
    act(&mut *dialog, &mut ctx, Action::Start);
    page.tick(&mut ctx);
    let names: Vec<_> = page
        .detail()
        .unwrap()
        .splits
        .iter()
        .map(|s| s.name.as_str())
        .collect();
    assert_eq!((names, page.selected), (vec!["Finish", "q"], 1));

    let edit = button(&page, Button::EditSplits);
    assert_eq!(pushed(page.handle(click(edit), &mut ctx)).title(), "Edit splits");
    fs::write(path, "<Run").unwrap();
    let message = pushed(act(&mut page, &mut ctx, Action::Sort));
    assert_eq!(message.title(), "That didn't work");
}

/// Settings can move the Games Root under the open page, to one that has the Game too.
#[test]
fn the_page_and_its_splits_editor_follow_the_games_root() {
    let (dir, mut ctx, mut page) = world();
    let old = make(&page, "Old");
    check(&mut page, &mut ctx);
    page.focus = Focus::List;
    let mut editor = pushed(act(&mut page, &mut ctx, Action::Sort));
    assert!(matches!(editor.tick(&mut ctx), Transition::None));

    ctx.games_root = dir.path().join("Moved");
    ctx.revision += 1;
    let folder = files::folder(&ctx.games_root, "snes", Path::new("snes/Alpha.sfc"));
    files::create(&folder, "Alpha", "New", &["Finish"]).unwrap();
    assert!(matches!(editor.tick(&mut ctx), Transition::Pop));
    assert!(matches!(
        act(&mut *editor, &mut ctx, Action::Options),
        Transition::Pop
    ));
    assert!(matches!(page.tick(&mut ctx), Transition::None));
    assert_eq!(names(&page), ["New"]);
    let mut dialog = pushed(act(&mut page, &mut ctx, Action::Options));
    act(&mut *dialog, &mut ctx, Action::Start);
    page.tick(&mut ctx);
    assert_eq!(names(&page), ["Any%", "New"]);
    assert_eq!(files::list(old.parent().unwrap()).unwrap().len(), 1);
}

#[test]
fn a_link_to_nothing_is_listed_until_its_file_is_there() {
    let (dir, mut ctx, mut page) = world();
    fs::create_dir_all(&page.folder).unwrap();
    let file = dir.path().join("drive/Any%.lss");
    std::os::unix::fs::symlink(&file, page.folder.join("Linked.lss")).unwrap();
    check(&mut page, &mut ctx);
    assert_eq!(names(&page), ["Linked"]);
    assert_eq!(page.buttons(), [Button::New, Button::Delete]);
    files::create(file.parent().unwrap(), "Alpha", "Any%", &["Finish"]).unwrap();
    check(&mut page, &mut ctx);
    assert_eq!(names(&page), ["Any%"]);
}

#[test]
fn a_taller_window_leaves_no_blank_rows() {
    let (_dir, mut ctx, mut page) = world();
    record(&make(&page, "A"), 60..80);
    for i in 0..9 {
        make(&page, &format!("Category {i}"));
    }
    check(&mut page, &mut ctx);
    page.scroll(Focus::List, 20);
    page.scroll(Focus::History, 20);
    assert_eq!(
        (page.list_top, page.history_top),
        (10 - list_rows(), 20 - history_rows())
    );
    crate::ui::with_h(1300.0, || {
        page.tick(&mut ctx);
        assert_eq!(
            (page.list_top, page.history_top),
            (10 - list_rows(), 20 - history_rows())
        );
    });
}
