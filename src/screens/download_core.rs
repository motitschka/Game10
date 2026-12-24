//! Downloading a Core the first time an Embedded Game needs it (FR-EMB-2, US-23, FR-CAR-10): a
//! modal progress screen pushed by `launch::confirm_game` when the Game's Core isn't installed
//! yet. Done starts the Game; Failed turns the screen into the usual message modal.

use crate::cores::{self, CoreInfo, Download, DownloadState};
use crate::ctx::{Ctx, Play};
use crate::screens::message::Message;
use crate::ui::Rect;
use crate::ui::desk;
use crate::ui::gfx::Gfx;
use crate::ui::input::{Action, Input, Pointer};
use crate::ui::nav::{Hint, Screen, Transition};

const TITLE: &str = "Downloading the Core";
const FAILED_TITLE: &str = "Couldn't download the Core";
/// The progress bar's height, and the space under it.
const BAR: (f32, f32) = (34.0, 30.0);

/// A Core's zip body is read in bytes; shown to the player in decimal megabytes.
fn human(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1_000_000.0)
}

/// "1.2 MB of 3.4 MB", or just the received size when the total is unknown.
fn progress_text(state: &DownloadState) -> String {
    match state {
        DownloadState::Running {
            received,
            total: Some(total),
        } => {
            format!("{} of {}", human(*received), human(*total))
        }
        DownloadState::Running {
            received,
            total: None,
        } => human(*received),
        DownloadState::Done(_) | DownloadState::Failed(_) => String::new(),
    }
}

/// Which archive is downloading right now. A Core with assets (PPSSPP) needs two, assets then Core
/// (FR-EMB-1); every other Core needs only the one.
enum Step {
    Assets(Download),
    Core(Download),
}

pub struct DownloadCore {
    /// What to play once the Core is in, slot and all.
    play: Play,
    core: &'static CoreInfo,
    step: Step,
    /// Whether this screen runs an assets step (always before the Core step): only
    /// [`DownloadCore::new_with_assets`] sets it, so the label counts steps this screen actually
    /// runs rather than going by [`CoreInfo::assets`] alone.
    assets_step: bool,
    progress: DownloadState,
    /// Set once the download fails; from then on this screen draws and behaves like `Message`.
    failed: Option<Message>,
    cancel_hit: Option<Rect>,
}

impl DownloadCore {
    /// Downloads just `core`'s library: a Core without assets, or one whose assets are already
    /// there.
    pub fn new(play: Play, core: &'static CoreInfo, download: Download) -> DownloadCore {
        DownloadCore::with_step(play, core, Step::Core(download), false)
    }

    /// Downloads `core`'s assets first, then its library (FR-EMB-1, FR-NEW-3).
    pub fn new_with_assets(play: Play, core: &'static CoreInfo, assets: Download) -> DownloadCore {
        DownloadCore::with_step(play, core, Step::Assets(assets), true)
    }

    fn with_step(play: Play, core: &'static CoreInfo, step: Step, assets_step: bool) -> DownloadCore {
        DownloadCore {
            play,
            core,
            step,
            assets_step,
            progress: DownloadState::Running {
                received: 0,
                total: None,
            },
            failed: None,
            cancel_hit: None,
        }
    }

    /// "Downloading the <Core> Core" or, for a two-step install, with its step count.
    fn label(&self) -> String {
        match &self.step {
            Step::Assets(_) => format!("Downloading the {} assets (1 of 2)", self.core.name),
            Step::Core(_) if self.assets_step => {
                format!("Downloading the {} Core (2 of 2)", self.core.name)
            }
            Step::Core(_) => format!("Downloading the {} Core", self.core.name),
        }
    }
}

impl Screen for DownloadCore {
    fn title(&self) -> &str {
        match &self.failed {
            Some(msg) => msg.title(),
            None => TITLE,
        }
    }

    fn is_modal(&self) -> bool {
        true
    }

    fn handle(&mut self, input: Input, ctx: &mut Ctx) -> Transition {
        if let Some(msg) = &mut self.failed {
            return msg.handle(input, ctx);
        }
        match input {
            Input::Action(Action::Back) | Input::Pointer(Pointer::Back) => Transition::Pop,
            Input::Pointer(Pointer::Click { x, y }) if self.cancel_hit.is_some_and(|r| r.contains(x, y)) => {
                Transition::Pop
            }
            _ => Transition::None,
        }
    }

    fn tick(&mut self, ctx: &mut Ctx) -> Transition {
        if self.failed.is_some() {
            return Transition::None;
        }
        let state = match &mut self.step {
            Step::Assets(d) => d.poll(),
            Step::Core(d) => d.poll(),
        };
        match state {
            DownloadState::Done(_) => match &self.step {
                Step::Assets(_) if cores::installed_path(&ctx.data_dir, self.core).is_file() => {
                    // The Core was already installed; only its assets were missing.
                    ctx.play = Some(self.play.clone());
                    Transition::Pop
                }
                Step::Assets(_) => {
                    let download = (ctx.start_download)(self.core, ctx.data_dir.clone());
                    self.step = Step::Core(download);
                    self.progress = DownloadState::Running {
                        received: 0,
                        total: None,
                    };
                    Transition::None
                }
                Step::Core(_) => {
                    ctx.play = Some(self.play.clone());
                    Transition::Pop
                }
            },
            DownloadState::Failed(text) => {
                self.failed = Some(Message::new(FAILED_TITLE, text));
                Transition::None
            }
            running @ DownloadState::Running { .. } => {
                self.progress = running;
                Transition::None
            }
        }
    }

    fn draw(&mut self, gfx: &mut Gfx<'_>, ctx: &Ctx) {
        if let Some(msg) = &mut self.failed {
            msg.draw(gfx, ctx);
            return;
        }
        let look = ctx.behind.look();
        let below = BAR.0 + BAR.1 + desk::BUTTON_H;
        // A line that is empty at first would have the dialog grow.
        let progress = match progress_text(&self.progress) {
            text if text.is_empty() => "Starting".to_owned(),
            text => text,
        };
        let room = desk::dialog(gfx, look, ("", &self.label(), &progress), below);
        let part = match self.progress {
            DownloadState::Running {
                received,
                total: Some(total),
            } if total > 0 => (received as f64 / total as f64) as f32,
            _ => 0.0,
        };
        desk::bar(gfx, Rect::new(room.x, room.y, room.w, BAR.0), look, part);
        let at = (room.x, room.y + BAR.0 + BAR.1);
        self.cancel_hit = Some(desk::button(gfx, at, look, "Cancel", true));
    }

    fn hints(&self) -> Vec<Hint> {
        match &self.failed {
            Some(msg) => msg.hints(),
            None => vec![Hint::new(&[Action::Back], "Cancel")],
        }
    }

    fn busy(&self) -> bool {
        self.failed.is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cores::PPSSPP;
    use crate::cores::SAMEBOY;
    use crate::cores::testing::{assets_zip, core_zip, spawn, spawn_assets, spawn_failing};
    use crate::ctx::Start;
    use crate::launch::{confirm_game, confirm_play};
    use crate::library::FoundGame;
    use crate::library::db::{GameRow, SortOrder};
    use std::fs;
    use std::thread;
    use std::time::{Duration, Instant};

    fn wait_for<F: FnMut(&mut DownloadCore) -> Option<T>, T>(screen: &mut DownloadCore, mut f: F) -> T {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(value) = f(screen) {
                return value;
            }
            assert!(Instant::now() < deadline, "timed out waiting for the download");
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn game(ctx: &mut Ctx) -> GameRow {
        let found = FoundGame {
            system: "gb",
            rel_path: "gb/Tetris.gb".into(),
            title: "Tetris".into(),
        };
        ctx.library.sync_system("gb", &[found], 0).unwrap();
        ctx.library.system_games("gb", SortOrder::AZ).unwrap().remove(0)
    }

    #[test]
    fn progress_text_shows_received_of_total_or_just_received() {
        assert_eq!(
            progress_text(&DownloadState::Running {
                received: 1_200_000,
                total: Some(3_400_000)
            }),
            "1.2 MB of 3.4 MB"
        );
        assert_eq!(
            progress_text(&DownloadState::Running {
                received: 500_000,
                total: None
            }),
            "0.5 MB"
        );
    }

    #[test]
    fn confirm_with_no_core_pushes_the_download_screen() {
        let mut ctx = Ctx::empty();
        let dir = tempfile::tempdir().unwrap();
        ctx.data_dir = dir.path().to_owned();
        let g = game(&mut ctx);
        ctx.start_download = Box::new(spawn_failing);
        assert!(matches!(confirm_game(&g, &mut ctx), Transition::Push(_)));
        assert!(ctx.play.is_none());
    }

    #[test]
    fn done_pops_and_sets_ctx_play() {
        let mut ctx = Ctx::empty();
        let dir = tempfile::tempdir().unwrap();
        ctx.data_dir = dir.path().to_owned();
        let g = game(&mut ctx);
        let download = spawn(&SAMEBOY, ctx.data_dir.clone(), core_zip(&SAMEBOY), None);
        let mut screen = DownloadCore::new(Play::resume(g.clone()), &SAMEBOY, download);
        wait_for(&mut screen, |s| match s.tick(&mut ctx) {
            Transition::Pop => Some(()),
            Transition::None => None,
            _ => panic!("unexpected transition"),
        });
        assert_eq!(ctx.play.as_ref().map(|p| p.game.id), Some(g.id));
    }

    /// Loading a Save State from the Options Menu (FR-DET-4) before the Core was ever downloaded
    /// still starts from the chosen slot once the download is done.
    #[test]
    fn a_launch_from_a_slot_keeps_its_slot_through_the_core_download() {
        let mut ctx = Ctx::empty();
        let dir = tempfile::tempdir().unwrap();
        ctx.data_dir = dir.path().to_owned();
        let g = game(&mut ctx);
        ctx.start_download = Box::new(|core, data_dir| spawn(core, data_dir, core_zip(core), None));
        let play = Play {
            game: g,
            start: Start::Slot(2),
        };
        let Transition::Push(mut screen) = confirm_play(play.clone(), &mut ctx) else {
            panic!("the Core download should start");
        };
        assert!(ctx.play.is_none(), "nothing plays before the Core is in");
        let deadline = Instant::now() + Duration::from_secs(10);
        while !matches!(screen.tick(&mut ctx), Transition::Pop) {
            assert!(Instant::now() < deadline, "timed out waiting for the download");
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(ctx.play, Some(play), "the Game, from slot 2");
    }

    #[test]
    fn failed_shows_the_message_with_the_cores_text() {
        let mut ctx = Ctx::empty();
        let dir = tempfile::tempdir().unwrap();
        ctx.data_dir = dir.path().to_owned();
        let g = game(&mut ctx);
        let download = spawn_failing(&SAMEBOY, ctx.data_dir.clone());
        let mut screen = DownloadCore::new(Play::resume(g), &SAMEBOY, download);
        wait_for(&mut screen, |s| {
            s.tick(&mut ctx);
            s.failed.is_some().then_some(())
        });
        let msg = screen.failed.unwrap();
        assert_eq!(msg.title, FAILED_TITLE);
        assert_eq!(
            msg.body,
            "Couldn't download the SameBoy Core. Check your internet connection."
        );
    }

    /// A Core-only download (PPSSPP with its assets already present) never says "(2 of 2)": that
    /// counted whether the Core has assets, true of PPSSPP regardless of whether an assets step runs.
    #[test]
    fn a_core_only_download_of_ppsspp_never_says_2_of_2() {
        let dir = tempfile::tempdir().unwrap();
        let g = GameRow {
            id: 1,
            system: "psp".into(),
            rel_path: "psp/Game.iso".into(),
            title: "Game".into(),
            search_title: "Game".into(),
            date_added: 0,
            last_played: None,
            playtime_secs: 0,
            favorite: false,
            release_date: None,
        };
        let download = spawn(&PPSSPP, dir.path().to_owned(), core_zip(&PPSSPP), None);
        let screen = DownloadCore::new(Play::resume(g), &PPSSPP, download);
        let label = screen.label();
        assert!(!label.contains("2 of 2"), "{label}");
    }

    /// With PPSSPP's Core already installed and only its assets missing, finishing the assets
    /// step plays straight away instead of downloading the Core again.
    #[test]
    fn assets_finishing_with_the_core_already_installed_skips_the_core_download() {
        let mut ctx = Ctx::empty();
        let dir = tempfile::tempdir().unwrap();
        ctx.data_dir = dir.path().to_owned();
        let g = game(&mut ctx);
        let core_path = crate::cores::installed_path(&ctx.data_dir, &PPSSPP);
        fs::create_dir_all(core_path.parent().unwrap()).unwrap();
        fs::write(&core_path, b"already installed").unwrap();
        ctx.start_download = Box::new(|_, _| panic!("the Core is already installed"));
        let assets = spawn_assets(
            ctx.data_dir.clone(),
            assets_zip(&[("PPSSPP/flash0/font/a.pgf", b"font data")]),
            None,
        );
        let mut screen = DownloadCore::new_with_assets(Play::resume(g.clone()), &PPSSPP, assets);
        wait_for(&mut screen, |s| match s.tick(&mut ctx) {
            Transition::Pop => Some(()),
            Transition::None => None,
            _ => panic!("unexpected transition"),
        });
        assert_eq!(ctx.play.as_ref().map(|p| p.game.id), Some(g.id));
    }

    #[test]
    fn back_cancels_and_pops() {
        let mut ctx = Ctx::empty();
        let dir = tempfile::tempdir().unwrap();
        ctx.data_dir = dir.path().to_owned();
        let g = game(&mut ctx);
        let download = spawn_failing(&SAMEBOY, ctx.data_dir.clone());
        let mut screen = DownloadCore::new(Play::resume(g), &SAMEBOY, download);
        assert!(matches!(
            screen.handle(Input::Action(Action::Back), &mut ctx),
            Transition::Pop
        ));
        assert!(matches!(
            screen.handle(Input::Pointer(Pointer::Back), &mut ctx),
            Transition::Pop
        ));
    }
}
