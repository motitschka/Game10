//! The Options Menu for one Game (FR-DET-3, FR-DET-4): a panel at the right of the picture, after
//! `options` in `design/panthalassa/32-checker-bay-screens.js`. With five Favorites already, adding a
//! sixth shows a picker of them in the same panel (FR-HOME-6, US-6). Rename takes the whole picture,
//! with a text field and an on-screen keyboard beside the shark (US-3): the menu stays one modal, so
//! saving closes it like every other action. Loading a Save State shows the Game's slots in the same
//! panel, each with its screenshot and time (FR-EMB-5), and starts the Game from the one chosen.
//! Delete save data shows what the Game has in the same panel, and deletes the part chosen once a
//! confirmation says so; the menu then shows what is left. Choose artwork opens the artwork picker
//! over the menu, its own modal, which goes back to the menu when done. A Wii Game has a Controller
//! row (FR-NEW-3): its choice, the Wii Remote and Nunchuk or the Classic Controller, changes in place
//! and is kept for the Game.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver, TryRecvError};

use crate::cores::{self, CoreInfo, InGameSaves, WiiController};
use crate::ctx::{self, Ctx, Play, Start};
use crate::launch;
use crate::library::db::GameRow;
use crate::screens::artwork_picker::ArtworkPicker;
use crate::screens::behind::{self, SIDE_HEAD, Shown, Typing};
use crate::screens::confirm::Confirm;
use crate::screens::message::Message;
use crate::session::states::{self, InGameSave, Rgb, SLOTS, SaveData, StatePaths};
use crate::session::{saves, sdl, switch_saves};
use crate::systems::{self, Kind};
use crate::ui::anim::{Eased, FADE_TAU};
use crate::ui::bay::{self, Palette, STEP, WHITE};
use crate::ui::cover;
use crate::ui::desk::{self, Words};
use crate::ui::gfx::{Gfx, Layer};
use crate::ui::input::{Action, Input, InputKind, Pointer};
use crate::ui::nav::{Covers, Hint, Screen, Transition};
use crate::ui::text_entry::{Outcome, TextEntry};
use crate::ui::{Rect, hit};

/// At most this many Favorites exist (FR-HOME-6).
pub const MAX_FAVORITES: usize = 5;

/// The space inside the panel, at its sides and under its last row.
const PAD: f32 = 30.0;
const PAD_BELOW: f32 = 22.0;
/// A row's height, and the least it is on a menu with so many that they'd reach the hint bar.
const ITEM_H: f32 = 74.0;
const PICK_H: f32 = 84.0;
const SLOT_GAP: f32 = 14.0;

/// The panel for `rows` rows, each `row_h` tall or less, so that it ends above the hint bar; and how
/// tall they are.
fn panel_for(rows: usize, row_h: f32, at_desk: bool) -> (Rect, f32) {
    let top = desk::side(0.0, at_desk).y;
    let room = desk::hints_top() - 12.0 - top - SIDE_HEAD - PAD_BELOW;
    let row_h = row_h.min((room / rows.max(1) as f32).floor());
    let h = SIDE_HEAD + rows as f32 * row_h + PAD_BELOW;
    (desk::side(h, at_desk), row_h)
}

/// The longest Display Title typing can make, in characters.
pub const MAX_TITLE_CHARS: usize = 100;

const THUMB_KEYS: [&str; SLOTS] = ["options-slot-1", "options-slot-2", "options-slot-3"];
/// The delete view's rows, in order.
const DELETE_ROWS: [SaveData; 4] = [
    SaveData::ResumeState,
    SaveData::SaveStates,
    SaveData::InGameSave,
    SaveData::Everything,
];

/// One action in the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Item {
    /// Add to or remove from Favorites.
    Favorite,
    /// Load one of the Game's Save States, with a slot picker; Embedded Systems only, and only
    /// selectable when a slot is filled.
    LoadSaveState,
    /// Play the Game from power-on, without its Resume State; Embedded Systems only (FR-DET-4).
    StartFromPowerOn,
    /// Delete the Game's Resume State, Save States, In-game Save or all of it, in a view of its
    /// own; Embedded Systems only, and only selectable when the Game has any (FR-DET-4).
    DeleteSaveData,
    /// Which controller the player's stands in for, a Wii Remote and Nunchuk or a Classic
    /// Controller, cycled in place and kept for the Game from its next start; Wii Games only
    /// (FR-NEW-3).
    Controller,
    /// Choose different Artwork from SteamGridDB, in the artwork picker (FR-ART-2).
    ChooseArtwork,
    /// Rename the Display Title; the file on disk stays as it is (FR-DET-5).
    Rename,
    Hide,
    ShowFile,
}

impl Item {
    fn label(self, favorite: bool) -> &'static str {
        match self {
            Item::Favorite if favorite => "Remove from favorites",
            Item::Favorite => "Add to favorites",
            Item::LoadSaveState => "Load save state",
            Item::StartFromPowerOn => "Start from power-on",
            Item::DeleteSaveData => "Delete save data",
            Item::Controller => "Controller",
            Item::ChooseArtwork => "Choose artwork",
            Item::Rename => "Rename",
            Item::Hide => "Hide game",
            Item::ShowFile => "Show file in file manager",
        }
    }

    /// Whether choosing it opens a further view, shown with an arrow.
    fn opens_view(self) -> bool {
        matches!(
            self,
            Item::LoadSaveState | Item::DeleteSaveData | Item::ChooseArtwork
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    List,
    /// Five Favorites exist: choose which one the Game replaces.
    Replace,
    /// Typing a new Display Title.
    Rename,
    /// Choose the Save State slot to start the Game from.
    Load,
    /// Choose which save data to delete.
    Delete,
}

/// A filled Save State slot as the slot picker shows it.
struct Slot {
    when: String,
    has_thumb: bool,
}

/// A slot as read on a thread: `None` when empty, else its time and screenshot.
type ReadSlot = Option<(Slot, Option<Rgb>)>;

pub struct OptionsMenu {
    /// How far the menu has come in, 0 to 1: the panel slides and fades in over the dimmed screen.
    appear: Eased,
    /// Where the panel was last drawn: a click outside it closes the menu.
    panel: Rect,
    game: GameRow,
    /// "<System> · <Playtime> played".
    meta: String,
    items: Vec<Item>,
    /// The controller a Wii Game plays with, which its Controller row shows; `None` for a Game of
    /// any other System.
    wii: Option<WiiController>,
    view: View,
    item: usize,
    /// Every Favorite, newest first, with whether its file is there, while the replace picker is
    /// open.
    favorites: Vec<(GameRow, bool)>,
    /// Whether each Save State slot is filled, slot 1 first; none for an External System.
    filled: Vec<bool>,
    /// When the Resume State was written, if there is one.
    resume_when: Option<String>,
    /// When the In-game Save was written, if there is one.
    srm_when: Option<String>,
    /// Where the Game's Save States are.
    states: StatePaths,
    /// The Game's In-game Save, as far as it can be deleted.
    save: InGameSave,
    /// Why there is no In-game Save to delete, when `save` is [`InGameSave::Kept`].
    kept: Option<Kept>,
    /// The Display Title of another Game in the library whose Core names its In-game Save file
    /// the same ([`InGameSaves::PerGame`], same file stem), so it can't be deleted on its own.
    shared_with: Option<String>,
    /// The Display Titles of the other visible Games in the same folder whose file has the same
    /// stem (`Zelda.sfc` and `Zelda.smc`): they share this Game's Resume State, Save States and
    /// `.srm`, so deleting those deletes theirs too.
    same_stem: Vec<String>,
    /// How many slots have a screenshot but no Save State: never filled, but left to delete.
    strays: usize,
    /// What a confirmed delete did, left by the confirmation for the next tick to show.
    deleted: Rc<RefCell<Option<Result<(), String>>>>,
    /// The slots' times and screenshots, slot 1 first, `None` when empty: read on a thread when
    /// the slot picker first opens (NFR-3), and empty until then.
    slots: Vec<Option<Slot>>,
    /// The slots being read.
    reading: Option<Receiver<Vec<ReadSlot>>>,
    /// Slot screenshots to hand to `Gfx` on the first draw: `None` forgets an old one.
    uploads: Vec<(usize, Option<Rgb>)>,
    /// The focused entry of the replace or slot picker.
    pick: usize,
    item_hits: Vec<(Rect, usize)>,
    pick_hits: Vec<(Rect, usize)>,
    /// The new Display Title being typed, while renaming.
    entry: Option<TextEntry>,
    /// The cleaned-up title a rename overrides, while renaming.
    cleaned: String,
    /// What the player last used, as of the last frame, for the rename hints.
    kind: InputKind,
}

impl OptionsMenu {
    /// The menu for `game`, its Save State slots read from under `ctx.games_root`.
    pub fn new(game: GameRow, ctx: &Ctx) -> OptionsMenu {
        let core = systems::by_id(&game.system).and_then(cores::for_system);
        OptionsMenu::with_core(game, ctx, core)
    }

    /// [`OptionsMenu::new`] with `core` as the Game's System's Core, if it has one.
    fn with_core(game: GameRow, ctx: &Ctx, core: Option<&'static CoreInfo>) -> OptionsMenu {
        let games_root = ctx.games_root.as_path();
        let system = systems::by_id(&game.system);
        let short = system.map_or("?", |s| s.short);
        let meta = match game.playtime_secs {
            0 => short.to_owned(),
            secs => format!("{short}, {} played", behind::playtime(secs)),
        };
        let embedded = system.is_some_and(|s| s.kind == Kind::Embedded);
        let wii = (game.system == "wii").then(|| {
            ctx.library.wii_controller(game.id).unwrap_or_else(|e| {
                eprintln!("panthalassa: can't read {}'s controller: {e}", game.title);
                WiiController::default()
            })
        });
        let items = [
            Item::Favorite,
            Item::LoadSaveState,
            Item::StartFromPowerOn,
            Item::DeleteSaveData,
            Item::Controller,
            Item::ChooseArtwork,
            Item::Rename,
            Item::Hide,
            Item::ShowFile,
        ]
        .into_iter()
        .filter(|&i| match i {
            // A Core without states has no Save States and no Resume State to skip.
            Item::LoadSaveState | Item::StartFromPowerOn => {
                embedded && core.is_none_or(|core| core.has_states())
            }
            Item::DeleteSaveData => embedded,
            Item::Controller => wii.is_some(),
            _ => true,
        })
        .collect();
        let rel_path = Path::new(&game.rel_path);
        let states = StatePaths::new(games_root, &game.system, rel_path);
        let kept = core.map_or(InGameSaves::SaveMemory, |core| core.saves);
        let (save, why_kept) = in_game_save(kept, core, games_root, &game);
        let shared_with = match kept {
            InGameSaves::PerGame { .. } => shared_save_game(ctx, &game, rel_path),
            InGameSaves::SaveMemory | InGameSaves::Shared | InGameSaves::PerApplication => None,
        };
        let (filled, resume_when, srm_when) = if embedded {
            read_save_data(&states, &save)
        } else {
            (Vec::new(), None, None)
        };
        let strays = if embedded { stray_thumbs(&states) } else { 0 };
        // A Switch Game's save goes by its application ID, not its file name (see `delete_what`).
        let same_stem = if embedded && kept != InGameSaves::PerApplication {
            same_stem_games(ctx, &game, rel_path)
        } else {
            Vec::new()
        };
        OptionsMenu {
            appear: Eased::new(0.0),
            panel: desk::side(0.0, false),
            game,
            meta,
            items,
            wii,
            view: View::List,
            item: 0,
            favorites: Vec::new(),
            filled,
            resume_when,
            srm_when,
            states,
            save,
            kept: why_kept,
            shared_with,
            same_stem,
            strays,
            deleted: Rc::default(),
            slots: Vec::new(),
            reading: None,
            uploads: Vec::new(),
            pick: 0,
            item_hits: Vec::new(),
            pick_hits: Vec::new(),
            entry: None,
            cleaned: String::new(),
            kind: InputKind::Controller,
        }
    }

    /// Whether `item` can be chosen; the others are greyed and skipped by focus.
    pub fn enabled(&self, item: Item) -> bool {
        match item {
            Item::LoadSaveState => self.filled() > 0,
            Item::DeleteSaveData => self.has(SaveData::Everything),
            Item::Favorite
            | Item::StartFromPowerOn
            | Item::Controller
            | Item::ChooseArtwork
            | Item::Rename
            | Item::Hide
            | Item::ShowFile => true,
        }
    }

    /// Why `item` is greyed, beside its label: a Game with nothing to delete because its In-game
    /// Save can't be told apart from other Games'.
    fn item_note(&self, item: Item) -> Option<String> {
        let kept = self
            .kept
            .filter(|_| item == Item::DeleteSaveData && !self.enabled(item))?;
        Some(kept.label())
    }

    /// Whether the Game has `what` to delete; `Everything` when it has any of it.
    fn has(&self, what: SaveData) -> bool {
        match what {
            SaveData::ResumeState => self.resume_when.is_some(),
            SaveData::SaveStates => self.leftover() > 0,
            SaveData::InGameSave => {
                self.kept.is_none() && self.shared_with.is_none() && self.srm_when.is_some()
            }
            SaveData::Everything => DELETE_ROWS[..3].iter().any(|&w| self.has(w)),
        }
    }

    /// The line under a delete view row: when it was written, how many slots are filled, or
    /// "None"; none under Everything.
    fn delete_sub(&self, what: SaveData) -> Option<String> {
        let none = || "None".to_owned();
        match what {
            SaveData::ResumeState => Some(self.resume_when.clone().unwrap_or_else(none)),
            SaveData::SaveStates => Some(match self.leftover() {
                0 => none(),
                n => format!("{n} of {SLOTS}"),
            }),
            SaveData::InGameSave => Some(match (&self.kept, &self.shared_with) {
                (Some(kept), _) => kept.label(),
                (None, Some(title)) => format!("Shared with {title}"),
                (None, None) => self.srm_when.clone().unwrap_or_else(none),
            }),
            SaveData::Everything => None,
        }
    }

    /// The confirmation before deleting `what`, which leaves what it did for [`Self::after_delete`].
    fn confirm_delete(&self, what: SaveData) -> Confirm {
        let title = match what {
            SaveData::ResumeState => "Delete the Resume State?".to_owned(),
            SaveData::SaveStates => match self.leftover() {
                1 => "Delete the Save State?".to_owned(),
                n => format!("Delete {n} Save States?"),
            },
            SaveData::InGameSave => "Delete the In-game Save?".to_owned(),
            SaveData::Everything => "Delete all save data?".to_owned(),
        };
        let body = self.delete_body(what);
        // A save file shared with another Game is never deleted, even under Everything.
        let save = match self.shared_with {
            Some(_) => InGameSave::Kept,
            None => self.save.clone(),
        };
        let (states, deleted) = (self.states.clone(), self.deleted.clone());
        // Hold mode (the owner's call): the row that opens this is itself chosen with Confirm, so
        // a double tap must not also delete it (see `screens::confirm` module docs).
        Confirm::hold(title, body, "Delete", "Hold to delete", move |ctx| {
            *deleted.borrow_mut() = Some(states::delete(what, &states, &save));
            // The Details Page's Save State count reloads.
            ctx.revision += 1;
        })
    }

    /// The line under the confirmation's question before deleting `what`.
    fn delete_body(&self, what: SaveData) -> String {
        let body = self.delete_what(what);
        match self.same_stem.as_slice() {
            [] => body,
            [title] => format!("{body} {title} shares these save files and loses them too."),
            titles => format!(
                "{body} {} share these save files and lose them too.",
                titles.join(", ")
            ),
        }
    }

    /// What deleting `what` deletes, in a sentence.
    fn delete_what(&self, what: SaveData) -> String {
        match what {
            // A Switch Game: its Core has no states, and its NAND has a folder per user.
            SaveData::InGameSave | SaveData::Everything if matches!(self.save, InGameSave::Folders(_)) => {
                "This Game's progress is deleted for good, for every user of the emulated Switch. Other \
                 files of the same Game, such as an update, share this save and lose it too."
                    .to_owned()
            }
            SaveData::ResumeState => {
                "The next launch starts from power-on. Your In-game Save and Save States stay.".to_owned()
            }
            SaveData::SaveStates => "They are deleted for good, with their screenshots.".to_owned(),
            SaveData::InGameSave => "Your in-game progress is deleted for good, and so is the Resume \
                 State. The next launch starts a new save file."
                .to_owned(),
            SaveData::Everything => match (&self.kept, &self.shared_with) {
                (None, None) => "The In-game Save, the Resume State and every Save State are \
                     deleted for good. The next launch starts a new save file."
                    .to_owned(),
                (Some(kept), _) => format!(
                    "The Resume State and every Save State are deleted for good. In-game Saves stay: \
                     {}.",
                    kept.reason()
                ),
                (None, Some(title)) => format!(
                    "The Resume State and every Save State are deleted for good. In-game Saves stay: \
                     shared with {title}."
                ),
            },
        }
    }

    /// Once a confirmed delete is done: re-reads what the Game has, goes back to the list when
    /// nothing is left to delete, and says so when something couldn't be deleted.
    fn after_delete(&mut self) -> Transition {
        let Some(done) = self.deleted.borrow_mut().take() else {
            return Transition::None;
        };
        (self.filled, self.resume_when, self.srm_when) = read_save_data(&self.states, &self.save);
        self.strays = stray_thumbs(&self.states);
        // The slot picker reads its slots afresh, and forgets the old screenshots.
        self.reading = None;
        self.slots.clear();
        self.uploads = (0..SLOTS).map(|i| (i, None)).collect();
        if !self.has(SaveData::Everything) {
            self.back_to_list();
        } else if !self.pickable(self.pick) {
            self.pick = self.first_pickable();
        }
        if !self.enabled(self.focused()) {
            self.move_item(-1);
        }
        match done {
            Ok(()) => Transition::None,
            Err(e) => Transition::Push(Box::new(Message::new("Couldn't delete save data", e))),
        }
    }

    /// How many Save States there are to delete: the filled slots and the slots with only a
    /// screenshot left.
    fn leftover(&self) -> usize {
        self.filled() + self.strays
    }

    /// How many Save State slots are filled.
    fn filled(&self) -> usize {
        self.filled.iter().filter(|&&f| f).count()
    }

    /// Reads the slots' times and screenshots on a thread, once.
    fn read_slots(&mut self) {
        if !self.slots.is_empty() || self.reading.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let states = self.states.clone();
        std::thread::spawn(move || {
            let slots = sdl::slot_infos(&states).into_iter().map(|info| {
                info.map(|info| {
                    let slot = Slot {
                        when: info.when,
                        has_thumb: info.thumb.is_some(),
                    };
                    (slot, info.thumb)
                })
            });
            let _ = tx.send(slots.collect());
        });
        self.reading = Some(rx);
    }

    /// Takes the slots once read, with their screenshots to upload.
    fn poll_slots(&mut self) {
        let Some(rx) = &self.reading else { return };
        match rx.try_recv() {
            Ok(read) => {
                self.reading = None;
                (self.slots, self.uploads) = read
                    .into_iter()
                    .enumerate()
                    .map(|(i, slot)| match slot {
                        Some((slot, thumb)) => (Some(slot), (i, thumb)),
                        None => (None, (i, None)),
                    })
                    .unzip();
            }
            Err(TryRecvError::Disconnected) => self.reading = None,
            Err(TryRecvError::Empty) => {}
        }
    }

    /// The focused entry of the replace or slot picker.
    pub fn picked(&self) -> usize {
        self.pick
    }

    pub fn items(&self) -> &[Item] {
        &self.items
    }

    pub fn view(&self) -> View {
        self.view
    }

    pub fn focused(&self) -> Item {
        self.items[self.item]
    }

    /// The controller the Controller row shows: a Wii Game's, `None` for any other.
    pub fn wii_controller(&self) -> Option<WiiController> {
        self.wii
    }

    /// Switches a Wii Game's controller to the other one and stores it for the Game; the menu
    /// stays open. With two choices, Left and Right both do this.
    fn change_controller(&mut self, ctx: &mut Ctx) {
        let Some(wii) = self.wii else { return };
        match ctx.library.set_wii_controller(self.game.id, wii.other()) {
            Ok(()) => self.wii = Some(wii.other()),
            Err(e) => eprintln!("panthalassa: can't change {}'s controller: {e}", self.game.title),
        }
    }

    /// Moves focus one step `dir` (-1 or 1), skipping actions that can't be chosen.
    fn move_item(&mut self, dir: isize) {
        let mut i = self.item as isize + dir;
        while (0..self.items.len() as isize).contains(&i) {
            if self.enabled(self.items[i as usize]) {
                self.item = i as usize;
                return;
            }
            i += dir;
        }
    }

    /// Whether the open picker's `i`th entry can be chosen: any Favorite, a filled slot, save
    /// data the Game has.
    fn pickable(&self, i: usize) -> bool {
        match self.view {
            View::List | View::Rename => false,
            View::Replace => i < self.favorites.len(),
            View::Load => self.filled.get(i).copied().unwrap_or(false),
            View::Delete => DELETE_ROWS.get(i).is_some_and(|&what| self.has(what)),
        }
    }

    /// How many entries the open picker has.
    fn pick_len(&self) -> usize {
        match self.view {
            View::List | View::Rename => 0,
            View::Replace => self.favorites.len(),
            View::Load => self.filled.len(),
            View::Delete => DELETE_ROWS.len(),
        }
    }

    /// The open picker's first entry that can be chosen, else 0.
    fn first_pickable(&self) -> usize {
        (0..self.pick_len()).find(|&i| self.pickable(i)).unwrap_or(0)
    }

    /// Moves picker focus one step `dir` (-1 or 1), skipping entries that can't be chosen.
    fn move_pick(&mut self, dir: isize) {
        let len = self.pick_len();
        let mut i = self.pick as isize + dir;
        while (0..len as isize).contains(&i) {
            if self.pickable(i as usize) {
                self.pick = i as usize;
                return;
            }
            i += dir;
        }
    }

    /// Chooses the open picker's `i`th entry, if it can be chosen.
    fn pick_at(&mut self, i: usize, ctx: &mut Ctx) -> Transition {
        if !self.pickable(i) {
            return Transition::None;
        }
        match self.view {
            View::Replace => self.replace(i, ctx),
            View::Load => self.play(Start::Slot(i + 1), ctx),
            View::Delete => Transition::Push(Box::new(self.confirm_delete(DELETE_ROWS[i]))),
            View::List | View::Rename => Transition::None,
        }
    }

    /// Starts the Game from `start`: a chosen slot's Save State or power-on (FR-DET-4). The menu
    /// closes; a Core download or a missing BIOS message takes its place.
    fn play(&mut self, start: Start, ctx: &mut Ctx) -> Transition {
        let play = Play {
            game: self.game.clone(),
            start,
        };
        match launch::confirm_play(play, ctx) {
            Transition::None => Transition::Pop,
            Transition::Push(screen) => Transition::Replace(screen),
            other => other,
        }
    }

    fn choose(&mut self, i: usize, ctx: &mut Ctx) -> Transition {
        let item = self.items[i];
        if !self.enabled(item) {
            return Transition::None;
        }
        self.item = i;
        let id = self.game.id;
        let done = match item {
            Item::Favorite if self.game.favorite => ctx.library.set_favorite(id, false, ctx::now()),
            // Absent Favorites count too: they come back with their file.
            Item::Favorite => match ctx.library.all_favorites() {
                Ok(favorites) if favorites.len() >= MAX_FAVORITES => {
                    self.favorites = favorites;
                    self.pick = 0;
                    self.view = View::Replace;
                    return Transition::None;
                }
                Ok(_) => ctx.library.set_favorite(id, true, ctx::now()),
                Err(e) => Err(e),
            },
            // A Hidden Game is no Favorite: it would count towards the five unseen.
            Item::Hide => ctx.library.hide_game(id),
            Item::ShowFile => {
                ctx.show_file_request = Some(ctx.games_root.join(&self.game.rel_path));
                return Transition::Pop;
            }
            Item::Rename => {
                self.cleaned = match ctx.library.cleaned_title(id) {
                    Ok(Some(cleaned)) => cleaned,
                    Ok(None) => self.game.title.clone(),
                    Err(e) => return finish(Err(e), ctx),
                };
                self.entry = Some(TextEntry::new(&self.game.title, MAX_TITLE_CHARS));
                self.view = View::Rename;
                return Transition::None;
            }
            Item::LoadSaveState => {
                self.read_slots();
                self.view = View::Load;
                self.pick = self.first_pickable();
                return Transition::None;
            }
            Item::StartFromPowerOn => return self.play(Start::PowerOn, ctx),
            Item::DeleteSaveData => {
                self.view = View::Delete;
                self.pick = self.first_pickable();
                return Transition::None;
            }
            Item::Controller => {
                self.change_controller(ctx);
                return Transition::None;
            }
            Item::ChooseArtwork => return Transition::Push(Box::new(ArtworkPicker::new(self.game.clone()))),
        };
        finish(done, ctx)
    }

    /// Replaces the `i`th Favorite with this Game.
    fn replace(&mut self, i: usize, ctx: &mut Ctx) -> Transition {
        let Some((old, _)) = self.favorites.get(i) else {
            return Transition::None;
        };
        match ctx.library.replace_favorite(old.id, self.game.id, ctx::now()) {
            Ok(()) => finish(Ok(()), ctx),
            Err(e) => {
                eprintln!("panthalassa: {e}");
                let body = format!(
                    "{} wasn't added, and your Favorites are as they were.",
                    self.game.title
                );
                Transition::Replace(Box::new(Message::new("Couldn't change Favorites", body)))
            }
        }
    }

    /// Saves the typed Display Title, trimmed. Empty, or the cleaned-up title, undoes the rename.
    fn save_rename(&mut self, ctx: &mut Ctx) -> Transition {
        let typed = self.entry.as_ref().map_or("", |e| e.text()).trim();
        let title = (!typed.is_empty() && typed != self.cleaned).then(|| typed.to_owned());
        finish(ctx.library.rename(self.game.id, title), ctx)
    }

    fn back_to_list(&mut self) {
        self.view = View::List;
        self.favorites.clear();
        self.entry = None;
    }

    fn draw_rename(&mut self, gfx: &mut Gfx<'_>, ctx: &Ctx) {
        let Some(entry) = &mut self.entry else {
            return;
        };
        let count = format!("{} / {MAX_TITLE_CHARS}", entry.text().chars().count());
        let line = format!("Leave it empty for “{}”. The file keeps its name.", self.cleaned);
        let typing = Typing {
            title: "Rename",
            shown: Shown::Game(&self.game),
            placeholder: &self.cleaned,
            masked: false,
            line: &line,
            count: &count,
            error: None,
        };
        behind::draw_typing(gfx, ctx, entry, &typing);
    }

    /// Draws the panel with its head, for `rows` rows below it; returns the first one's place. The next
    /// one is right under it.
    fn draw_side(
        &mut self,
        gfx: &mut Gfx<'_>,
        ctx: &Ctx,
        (rows, row_h): (usize, f32),
        line: &str,
    ) -> (Rect, Palette) {
        let look = ctx.behind.look();
        let (panel, row_h) = panel_for(rows, row_h, ctx.behind.is_desk());
        self.panel = panel;
        bay::panel(gfx, panel, STEP, look.ink, look.paper);
        behind::side_head(gfx, ctx, look, panel, &self.game, line);
        let first = Rect::new(panel.x + PAD, panel.y + SIDE_HEAD, panel.w - 2.0 * PAD, row_h);
        (first, look)
    }

    fn draw_list(&mut self, gfx: &mut Gfx<'_>, ctx: &Ctx) {
        let line = self.meta.clone();
        let (mut r, look) = self.draw_side(gfx, ctx, (self.items.len(), ITEM_H), &line);
        for (i, &item) in self.items.iter().enumerate() {
            let enabled = self.enabled(item);
            let note = self.item_note(item).unwrap_or_default();
            let value = match item {
                Item::LoadSaveState => format!("{} of {SLOTS}", self.filled()),
                Item::Controller => self.wii.map_or_else(String::new, |wii| wii.label().to_owned()),
                _ => String::new(),
            };
            let row = Words {
                name: item.label(self.game.favorite),
                sub: &note,
                value: &value,
                steps: item == Item::Controller,
                opens: item.opens_view(),
                ..Words::default()
            };
            desk::faded(gfx, enabled, |gfx| row_at(gfx, r, look, i == self.item, row));
            self.item_hits.push((r, i));
            r.y += r.h;
        }
    }

    /// The slot picker: each slot's screenshot, name and time, the empty ones faded and never focused.
    fn draw_load(&mut self, gfx: &mut Gfx<'_>, ctx: &Ctx) {
        let w = (desk::side(0.0, false).w - 2.0 * PAD - (SLOTS - 1) as f32 * SLOT_GAP) / SLOTS as f32;
        let (first, look) = self.draw_side(gfx, ctx, (1, desk::slot_h(w)), "Start from which slot?");
        for (i, &filled) in self.filled.iter().enumerate() {
            // A filled slot not read yet shows no time or screenshot for now.
            let slot = self.slots.get(i).and_then(Option::as_ref);
            let r = Rect {
                x: first.x + i as f32 * (w + SLOT_GAP),
                w,
                ..first
            };
            let when = match slot {
                Some(slot) => slot.when.as_str(),
                None if filled => "…",
                None => "Nothing saved",
            };
            let image = slot.filter(|slot| slot.has_thumb).map(|_| THUMB_KEYS[i]);
            let empty = if filled { "" } else { "Empty" };
            let chosen = i == self.pick && filled;
            desk::faded(gfx, filled, |gfx| {
                desk::slot(gfx, r, look, chosen, i + 1, (image, empty, when));
            });
            self.pick_hits.push((r, i));
        }
    }

    /// The delete view: what the Game has of each kind of save data, the kinds it has none of
    /// dimmed and never focused.
    fn draw_delete(&mut self, gfx: &mut Gfx<'_>, ctx: &Ctx) {
        let rows = (DELETE_ROWS.len(), PICK_H);
        let (mut r, look) = self.draw_side(gfx, ctx, rows, "Delete which save data?");
        for (i, &what) in DELETE_ROWS.iter().enumerate() {
            let has = self.has(what);
            let sub = self.delete_sub(what).unwrap_or_default();
            let row = Words {
                name: delete_label(what),
                sub: &sub,
                ..Words::default()
            };
            desk::faded(gfx, has, |gfx| row_at(gfx, r, look, has && i == self.pick, row));
            self.pick_hits.push((r, i));
            r.y += r.h;
        }
    }

    fn draw_replace(&mut self, gfx: &mut Gfx<'_>, ctx: &Ctx) {
        const ROW_H: f32 = 108.0;
        let rows = (self.favorites.len(), ROW_H);
        let line = format!("You have {MAX_FAVORITES} Favorites. Replace which?");
        let (mut r, look) = self.draw_side(gfx, ctx, rows, &line);
        for (i, (game, present)) in self.favorites.iter().enumerate() {
            let on = desk::look_of(look, i == self.pick);
            if i == self.pick {
                desk::plate(gfx, r, look, true);
            }
            let art = Rect::new(r.x + 24.0, r.y + 12.0, (r.h - 24.0) / 1.5, r.h - 24.0);
            gfx.fill_rect(art.inset(-3.0), WHITE);
            cover::draw_bay(gfx, art, game, &ctx.artwork.cover(&ctx.library, game));
            let short = systems::by_id(&game.system).map_or("?", |s| s.short);
            let sub = if *present {
                short.to_owned()
            } else {
                format!("{short}, file not found")
            };
            let row = Words {
                name: &game.title,
                sub: &sub,
                ..Words::default()
            };
            let rest = Rect::new(r.x + 72.0, r.y, r.w - 72.0, r.h);
            desk::row_words(gfx, rest, on, row);
            self.pick_hits.push((r, i));
            r.y += r.h;
        }
    }
}

/// A row in the panel: it lies on a plate of its own only while it is chosen.
fn row_at(gfx: &mut Gfx<'_>, r: Rect, look: Palette, chosen: bool, row: Words<'_>) {
    if chosen {
        desk::plate(gfx, r, look, true);
    }
    desk::row_words(gfx, r, desk::look_of(look, chosen), row);
}

/// Why a Game's In-game Save can't be deleted here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kept {
    /// This Core keeps the In-game Saves of every Game of the System together
    /// ([`InGameSaves::Shared`]).
    ByCore(&'static str),
    /// Switch homebrew writes its files to the emulated SD card, where nothing says whose they are.
    OnSdCard,
    /// Which folder is this Switch Game's can only be read with the player's keys.
    NeedsKeys,
    /// The Switch Game's file doesn't say which folder is its own.
    Unknown,
}

impl Kept {
    /// The line under the delete view's In-game Save.
    fn label(self) -> String {
        match self {
            Kept::ByCore(core) => format!("Kept by {core}"),
            Kept::OnSdCard => "On the emulated SD card".to_owned(),
            Kept::NeedsKeys => "Needs your prod.keys".to_owned(),
            Kept::Unknown => "Save not identified".to_owned(),
        }
    }

    /// Why In-game Saves stay when everything else goes, as the end of a sentence.
    fn reason(self) -> String {
        match self {
            Kept::ByCore(core) => format!("{core} keeps them itself"),
            Kept::OnSdCard => "homebrew keeps its files on the emulated SD card".to_owned(),
            Kept::NeedsKeys => "Panthalassa needs your prod.keys to find them".to_owned(),
            Kept::Unknown => "Panthalassa can't read from this file which are its own".to_owned(),
        }
    }
}

/// The In-game Save of `game`, whose Core `core` keeps them the way `saves` says, or why it can't be
/// deleted. A Switch Game's file headers are read for it, a few kilobytes.
fn in_game_save(
    saves: InGameSaves,
    core: Option<&'static CoreInfo>,
    games_root: &Path,
    game: &GameRow,
) -> (InGameSave, Option<Kept>) {
    let rel_path = Path::new(&game.rel_path);
    if let Some(file) = saves::in_game_save_path(saves, games_root, &game.system, rel_path) {
        return (InGameSave::File(file), None);
    }
    let kept = |why| (InGameSave::Kept, Some(why));
    if saves != InGameSaves::PerApplication {
        return kept(Kept::ByCore(core.map_or("its Core", |core| core.name)));
    }
    let path = games_root.join(rel_path);
    let prod_keys = cores::SWITCH_KEYS.dir(games_root).join("prod.keys");
    if core.is_some_and(|core| core.keys_for(&path).is_none()) {
        return kept(Kept::OnSdCard);
    }
    if !prod_keys.is_file() {
        return kept(Kept::NeedsKeys);
    }
    match switch_saves::application_id(&path, &prod_keys) {
        Ok(Some(id)) => {
            let nand = saves::save_dir(games_root, &game.system);
            (InGameSave::Folders(switch_saves::save_folders(&nand, id)), None)
        }
        Ok(None) => kept(Kept::Unknown),
        Err(e) => {
            eprintln!(
                "panthalassa: can't tell which In-game Save is {}'s: {e}",
                game.title
            );
            kept(Kept::Unknown)
        }
    }
}

/// Whether each Save State slot of `states` is filled, and when the Resume State and the In-game
/// Save `save` were written, if they exist: file metadata only, cheap enough for the UI thread.
fn read_save_data(states: &StatePaths, save: &InGameSave) -> (Vec<bool>, Option<String>, Option<String>) {
    let filled = (1..=SLOTS).map(|n| states.slot(n).is_file()).collect();
    let resume = InGameSave::File(states.resume()).modified();
    (
        filled,
        resume.map(sdl::when_label),
        save.modified().map(sdl::when_label),
    )
}

/// The Display Title of another Game of `game`'s System in the library whose file has the same
/// stem ([`saves::per_game_stem`]), so an `InGameSaves::PerGame` Core would name its In-game Save
/// file the same for both. `None` when no other Game shares it.
fn shared_save_game(ctx: &Ctx, game: &GameRow, rel_path: &Path) -> Option<String> {
    let stem = saves::per_game_stem(rel_path);
    ctx.library
        .system_games(&game.system, Default::default())
        .ok()?
        .into_iter()
        .find(|other| other.id != game.id && saves::per_game_stem(Path::new(&other.rel_path)) == stem)
        .map(|other| other.title)
}

/// How many slots of `states` have a screenshot but no Save State.
fn stray_thumbs(states: &StatePaths) -> usize {
    (1..=SLOTS)
        .filter(|&n| states.thumb(n).is_file() && !states.slot(n).is_file())
        .count()
}

/// The Display Titles of the other visible Games in `game`'s folder whose file has the same stem,
/// so the same Resume State, Save State and `.srm` file names. A hidden Game or one whose file is
/// gone isn't listed: the library doesn't offer it.
fn same_stem_games(ctx: &Ctx, game: &GameRow, rel_path: &Path) -> Vec<String> {
    let (stem, folder) = (rel_path.file_stem(), rel_path.parent());
    // Hidden Games lose the files too, so they are named as well.
    let visible = ctx
        .library
        .system_games(&game.system, Default::default())
        .unwrap_or_default();
    let hidden = ctx.library.hidden_games().unwrap_or_default();
    visible
        .into_iter()
        .chain(hidden.into_iter().filter(|g| g.system == game.system))
        .filter(|other| {
            let other_path = Path::new(&other.rel_path);
            other.id != game.id && other_path.file_stem() == stem && other_path.parent() == folder
        })
        .map(|other| other.title)
        .collect()
}

/// A delete view row's name.
fn delete_label(what: SaveData) -> &'static str {
    match what {
        SaveData::ResumeState => "Resume State",
        SaveData::SaveStates => "Save States",
        SaveData::InGameSave => "In-game Save",
        SaveData::Everything => "Everything",
    }
}

/// Ends an action: the library changed, so screens reload; the menu closes.
fn finish(done: Result<(), crate::library::db::DbError>, ctx: &mut Ctx) -> Transition {
    if let Err(e) = done {
        eprintln!("panthalassa: {e}");
    }
    ctx.revision += 1;
    Transition::Pop
}

impl Screen for OptionsMenu {
    fn title(&self) -> &str {
        &self.game.title
    }

    fn is_modal(&self) -> bool {
        true
    }

    fn covers(&self) -> Covers {
        match self.view {
            View::Rename => Covers::All,
            _ => Covers::Side,
        }
    }

    fn handle(&mut self, input: Input, ctx: &mut Ctx) -> Transition {
        if let Some(entry) = &mut self.entry {
            match entry.handle(input) {
                Outcome::Submit => return self.save_rename(ctx),
                Outcome::Cancel => self.back_to_list(),
                Outcome::None | Outcome::Changed => {}
            }
            return Transition::None;
        }
        let list = self.view == View::List;
        match input {
            Input::Action(Action::Up) if list => self.move_item(-1),
            Input::Action(Action::Down) if list => self.move_item(1),
            Input::Action(Action::Confirm) if list => return self.choose(self.item, ctx),
            Input::Action(Action::Left | Action::Right) if list && self.focused() == Item::Controller => {
                self.change_controller(ctx)
            }
            Input::Action(Action::Back) | Input::Pointer(Pointer::Back) if list => return Transition::Pop,
            // The slots are next to each other, everything else is a list.
            Input::Action(Action::Up | Action::Left) => self.move_pick(-1),
            Input::Action(Action::Down | Action::Right) => self.move_pick(1),
            Input::Action(Action::Confirm) => return self.pick_at(self.pick, ctx),
            Input::Action(Action::Back) | Input::Pointer(Pointer::Back) => self.back_to_list(),
            Input::Pointer(Pointer::Move { x, y }) => {
                if let Some(i) = hit(&self.item_hits, x, y).filter(|&i| list && self.enabled(self.items[i])) {
                    self.item = i;
                } else if let Some(i) = hit(&self.pick_hits, x, y).filter(|&i| self.pickable(i)) {
                    self.pick = i;
                }
            }
            Input::Pointer(Pointer::Click { x, y }) if !self.panel.contains(x, y) => {
                return if list { Transition::Pop } else { Transition::None };
            }
            Input::Pointer(Pointer::Click { x, y }) => {
                if let Some(i) = hit(&self.item_hits, x, y).filter(|_| list) {
                    return self.choose(i, ctx);
                } else if let Some(i) = hit(&self.pick_hits, x, y).filter(|_| !list) {
                    return self.pick_at(i, ctx);
                }
            }
            _ => {}
        }
        Transition::None
    }

    fn tick(&mut self, _: &mut Ctx) -> Transition {
        self.poll_slots();
        self.after_delete()
    }

    fn busy(&self) -> bool {
        self.reading.is_some()
    }

    fn draw(&mut self, gfx: &mut Gfx<'_>, ctx: &Ctx) {
        self.kind = ctx.input_kind;
        self.poll_slots();
        for (i, thumb) in self.uploads.drain(..) {
            gfx.set_image(THUMB_KEYS[i], thumb.as_ref());
        }
        self.appear.set(1.0);
        let t = self.appear.step(ctx.animate, FADE_TAU);
        self.item_hits.clear();
        self.pick_hits.clear();
        if self.view == View::Rename {
            return self.draw_rename(gfx, ctx);
        }
        let layer = Layer {
            dx: (1.0 - t) * SLIDE_IN,
            dy: 0.0,
            opacity: t,
        };
        gfx.with_layer(layer, |gfx| match self.view {
            View::Load => self.draw_load(gfx, ctx),
            View::Delete => self.draw_delete(gfx, ctx),
            View::Replace => self.draw_replace(gfx, ctx),
            View::List | View::Rename => self.draw_list(gfx, ctx),
        });
    }

    fn hints(&self) -> Vec<Hint> {
        self.hints_for_view()
    }

    fn text_input(&self) -> bool {
        self.view == View::Rename
    }
}

/// How far the panel slides in from, in logical pixels.
const SLIDE_IN: f32 = 72.0;

impl OptionsMenu {
    fn hints_for_view(&self) -> Vec<Hint> {
        match self.view {
            View::List if self.focused() == Item::Controller => vec![
                Hint::new(&[Action::Left, Action::Right], "Change"),
                Hint::new(&[Action::Back], "Close"),
            ],
            View::List => vec![
                Hint::new(&[Action::Confirm], "Choose"),
                Hint::new(&[Action::Back], "Close"),
            ],
            View::Replace => vec![
                Hint::new(&[Action::Confirm], "Replace"),
                Hint::new(&[Action::Back], "Back"),
            ],
            View::Rename => TextEntry::hints(self.kind, "Save"),
            View::Load => vec![
                Hint::new(&[Action::Confirm], "Load"),
                Hint::new(&[Action::Back], "Back"),
            ],
            View::Delete => vec![
                Hint::new(&[Action::Confirm], "Delete"),
                Hint::new(&[Action::Back], "Back"),
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    /// Where the panel is in the tests that click on it.
    const PANEL: Rect = Rect::new(1170.0, 126.0, 690.0, 860.0);

    use super::*;
    use crate::library::FoundGame;
    use crate::library::db::{Shelf, SortOrder};
    use crate::ui::input::TextInput;

    /// A Ctx with a temporary Games Root holding `n` SNES Games, "G0" to "G<n-1>".
    fn world(n: usize) -> (tempfile::TempDir, Ctx, Vec<GameRow>) {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = Ctx::empty();
        ctx.games_root = dir.path().join("Games");
        let found: Vec<_> = (0..n)
            .map(|i| FoundGame {
                system: "snes",
                rel_path: format!("snes/G{i}.sfc"),
                title: format!("G{i}"),
            })
            .collect();
        ctx.library.sync_system("snes", &found, 0).unwrap();
        let games = ctx.library.system_games("snes", SortOrder::AZ).unwrap();
        (dir, ctx, games)
    }

    fn act(menu: &mut OptionsMenu, ctx: &mut Ctx, action: Action) -> Transition {
        menu.handle(Input::Action(action), ctx)
    }

    fn fresh(ctx: &Ctx, game: &GameRow) -> GameRow {
        ctx.library.game(game.id).unwrap().unwrap()
    }

    fn favorite_ids(ctx: &Ctx) -> Vec<i64> {
        let mut ids: Vec<_> = ctx
            .library
            .shelf(Shelf::Favorites, None)
            .unwrap()
            .iter()
            .map(|g| g.id)
            .collect();
        ids.sort();
        ids
    }

    #[test]
    fn favorite_toggles_and_the_menu_closes() {
        let (_dir, mut ctx, games) = world(1);
        let mut menu = OptionsMenu::new(games[0].clone(), &ctx);
        assert_eq!(menu.focused(), Item::Favorite, "focus starts on Favorite");
        assert_eq!(Item::Favorite.label(menu.game.favorite), "Add to favorites");
        let revision = ctx.revision;
        assert!(matches!(
            act(&mut menu, &mut ctx, Action::Confirm),
            Transition::Pop
        ));
        assert!(fresh(&ctx, &games[0]).favorite);
        assert!(ctx.revision > revision, "screens reload");

        let mut menu = OptionsMenu::new(fresh(&ctx, &games[0]), &ctx);
        assert_eq!(Item::Favorite.label(menu.game.favorite), "Remove from favorites");
        assert!(matches!(
            act(&mut menu, &mut ctx, Action::Confirm),
            Transition::Pop
        ));
        assert!(!fresh(&ctx, &games[0]).favorite);
    }

    /// Five Favorites, G0 to G4, favorited in that order, and a menu for G5.
    fn five_favorites() -> (tempfile::TempDir, Ctx, Vec<GameRow>, OptionsMenu) {
        let (dir, ctx, games) = world(6);
        for (i, game) in games[..5].iter().enumerate() {
            ctx.library.set_favorite(game.id, true, i as i64).unwrap();
        }
        let menu = OptionsMenu::new(games[5].clone(), &ctx);
        (dir, ctx, games, menu)
    }

    #[test]
    fn favorite_with_five_favorites_opens_a_picker_and_the_one_picked_is_replaced() {
        let (_dir, mut ctx, games, mut menu) = five_favorites();
        assert!(matches!(
            act(&mut menu, &mut ctx, Action::Confirm),
            Transition::None
        ));
        assert_eq!(menu.view(), View::Replace);
        assert_eq!(menu.hints()[0], Hint::new(&[Action::Confirm], "Replace"));
        let shown: Vec<_> = menu.favorites.iter().map(|(g, _)| g.title.as_str()).collect();
        assert_eq!(shown, ["G4", "G3", "G2", "G1", "G0"], "the five, newest first");
        assert!(!fresh(&ctx, &games[5]).favorite, "nothing changes yet");

        act(&mut menu, &mut ctx, Action::Down);
        act(&mut menu, &mut ctx, Action::Down);
        assert!(matches!(
            act(&mut menu, &mut ctx, Action::Confirm),
            Transition::Pop
        ));
        let mut want = vec![games[0].id, games[1].id, games[3].id, games[4].id, games[5].id];
        want.sort();
        assert_eq!(favorite_ids(&ctx), want, "G2 made way for G5");
    }

    /// G0's file is away (a drive unplugged): it still counts towards the five, the picker offers
    /// it, and when the file returns there are still five Favorites.
    #[test]
    fn an_absent_favorite_still_counts_and_the_picker_offers_it() {
        let (_dir, mut ctx, games, mut menu) = five_favorites();
        let found = |present: &[usize]| -> Vec<FoundGame> {
            present
                .iter()
                .map(|i| FoundGame {
                    system: "snes",
                    rel_path: format!("snes/G{i}.sfc"),
                    title: format!("G{i}"),
                })
                .collect()
        };
        ctx.library
            .sync_system("snes", &found(&[1, 2, 3, 4, 5]), 0)
            .unwrap();
        assert_eq!(favorite_ids(&ctx).len(), 4, "Home shows four");
        assert!(matches!(
            act(&mut menu, &mut ctx, Action::Confirm),
            Transition::None
        ));
        assert_eq!(menu.view(), View::Replace, "but Favorites are full");
        let shown: Vec<_> = menu
            .favorites
            .iter()
            .map(|(g, p)| (g.title.as_str(), *p))
            .collect();
        assert_eq!(
            shown,
            [
                ("G4", true),
                ("G3", true),
                ("G2", true),
                ("G1", true),
                ("G0", false)
            ]
        );
        act(&mut menu, &mut ctx, Action::Back);
        act(&mut menu, &mut ctx, Action::Back);
        ctx.library
            .sync_system("snes", &found(&[0, 1, 2, 3, 4, 5]), 0)
            .unwrap();
        assert_eq!(
            favorite_ids(&ctx).len(),
            MAX_FAVORITES,
            "G0 is back, and still five"
        );
        assert!(!fresh(&ctx, &games[5]).favorite);

        // Replacing the absent G0 makes way for G5.
        ctx.library
            .sync_system("snes", &found(&[1, 2, 3, 4, 5]), 0)
            .unwrap();
        let mut menu = OptionsMenu::new(fresh(&ctx, &games[5]), &ctx);
        act(&mut menu, &mut ctx, Action::Confirm);
        for _ in 0..4 {
            act(&mut menu, &mut ctx, Action::Down);
        }
        assert!(matches!(
            act(&mut menu, &mut ctx, Action::Confirm),
            Transition::Pop
        ));
        ctx.library
            .sync_system("snes", &found(&[0, 1, 2, 3, 4, 5]), 0)
            .unwrap();
        assert_eq!(favorite_ids(&ctx).len(), MAX_FAVORITES);
        assert!(fresh(&ctx, &games[5]).favorite && !fresh(&ctx, &games[0]).favorite);
    }

    #[test]
    fn a_click_on_a_favorite_in_the_picker_replaces_it() {
        let (_dir, mut ctx, games, mut menu) = five_favorites();
        act(&mut menu, &mut ctx, Action::Confirm);
        menu.panel = PANEL;
        menu.pick_hits = vec![(Rect::new(PANEL.x, 400.0, 100.0, 100.0), 4)];
        let at = Input::Pointer(Pointer::Click {
            x: PANEL.x + 10.0,
            y: 410.0,
        });
        assert!(matches!(menu.handle(at, &mut ctx), Transition::Pop));
        assert!(!fresh(&ctx, &games[0]).favorite, "G0 is the 5th, oldest");
        assert!(fresh(&ctx, &games[5]).favorite);
        assert_eq!(favorite_ids(&ctx).len(), MAX_FAVORITES);
    }

    #[test]
    fn a_failed_replacement_says_so_and_keeps_the_favorites() {
        let (_dir, mut ctx, games, mut menu) = five_favorites();
        let before = favorite_ids(&ctx);
        ctx.library.fail_favoriting(games[5].id);
        act(&mut menu, &mut ctx, Action::Confirm);
        match act(&mut menu, &mut ctx, Action::Confirm) {
            Transition::Replace(message) => assert_eq!(message.title(), "Couldn't change Favorites"),
            _ => panic!("expected a message in the menu's place"),
        }
        assert_eq!(favorite_ids(&ctx), before, "G4 is still a Favorite");
    }

    #[test]
    fn back_from_the_favorite_picker_changes_nothing() {
        let (_dir, mut ctx, _games, mut menu) = five_favorites();
        let before = favorite_ids(&ctx);
        act(&mut menu, &mut ctx, Action::Confirm);
        act(&mut menu, &mut ctx, Action::Down);
        let revision = ctx.revision;
        let outside = Input::Pointer(Pointer::Click { x: 10.0, y: 10.0 });
        assert!(
            matches!(menu.handle(outside, &mut ctx), Transition::None),
            "a click outside"
        );
        assert_eq!(menu.view(), View::Replace);
        assert!(matches!(act(&mut menu, &mut ctx, Action::Back), Transition::None));
        assert_eq!(menu.view(), View::List, "Back returns to the list");
        assert_eq!(menu.focused(), Item::Favorite);
        assert!(matches!(act(&mut menu, &mut ctx, Action::Back), Transition::Pop));
        assert_eq!(favorite_ids(&ctx), before);
        assert_eq!(ctx.revision, revision);
    }

    #[test]
    fn an_action_that_cant_be_chosen_is_listed_but_not_selectable() {
        let (_dir, mut ctx, games) = world(1);
        let mut menu = OptionsMenu::new(games[0].clone(), &ctx);
        use Item::*;
        assert_eq!(
            menu.items(),
            [
                Favorite,
                LoadSaveState,
                StartFromPowerOn,
                DeleteSaveData,
                ChooseArtwork,
                Rename,
                Hide,
                ShowFile
            ]
        );
        assert!(!menu.enabled(LoadSaveState), "no Save State to load");
        assert!(!menu.enabled(DeleteSaveData), "no save data to delete");
        act(&mut menu, &mut ctx, Action::Down);
        assert_eq!(menu.focused(), StartFromPowerOn, "focus skips it");
        act(&mut menu, &mut ctx, Action::Down);
        assert_eq!(menu.focused(), ChooseArtwork, "and Delete save data");
        act(&mut menu, &mut ctx, Action::Up);
        act(&mut menu, &mut ctx, Action::Up);
        assert_eq!(menu.focused(), Favorite);
        act(&mut menu, &mut ctx, Action::Up);
        assert_eq!(menu.focused(), Favorite, "and stops at the ends");

        menu.panel = PANEL;
        menu.item_hits = vec![(Rect::new(PANEL.x, 300.0, 100.0, 50.0), 1)];
        menu.handle(
            Input::Pointer(Pointer::Move {
                x: PANEL.x + 1.0,
                y: 301.0,
            }),
            &mut ctx,
        );
        assert_eq!(menu.focused(), Favorite, "nor does the pointer focus them");
        let click = Input::Pointer(Pointer::Click {
            x: PANEL.x + 1.0,
            y: 301.0,
        });
        assert!(matches!(menu.handle(click, &mut ctx), Transition::None));
        assert!(!fresh(&ctx, &games[0]).favorite);
    }

    #[test]
    fn choose_artwork_opens_the_artwork_picker_over_the_menu_and_back_returns_to_it() {
        use crate::ui::nav::{Flow, Hits, Nav};
        let (_dir, mut ctx, games) = world(1);
        let mut menu = OptionsMenu::new(games[0].clone(), &ctx);
        act(&mut menu, &mut ctx, Action::Down);
        act(&mut menu, &mut ctx, Action::Down);
        assert_eq!(menu.focused(), Item::ChooseArtwork);
        assert!(menu.enabled(Item::ChooseArtwork));
        let mut nav = Nav::single(Box::new(OptionsMenu::new(games[0].clone(), &ctx)));
        nav.push(Box::new(menu));
        let press = |nav: &mut Nav, ctx: &mut Ctx, action| {
            assert_eq!(
                nav.handle(Input::Action(action), &Hits::default(), ctx),
                Flow::Continue
            );
        };
        let revision = ctx.revision;
        press(&mut nav, &mut ctx, Action::Confirm);
        assert_eq!(nav.depth(), 3, "the picker is pushed over the menu");
        assert_eq!(nav.top().title(), "Choose artwork");
        assert!(nav.top().is_modal());
        press(&mut nav, &mut ctx, Action::Back);
        assert_eq!(nav.depth(), 2, "Back returns to the menu");
        assert_eq!(nav.top().title(), "G0");
        assert_eq!(ctx.revision, revision, "nothing changed");
    }

    #[test]
    fn save_data_items_are_listed_for_embedded_systems_only() {
        let mut game = world(1).2.remove(0);
        game.system = "wiiu".into();
        use Item::*;
        let mut ctx = Ctx::empty();
        ctx.games_root = PathBuf::from("/nonexistent");
        assert_eq!(
            OptionsMenu::new(game, &ctx).items(),
            [Favorite, ChooseArtwork, Rename, Hide, ShowFile]
        );
    }

    #[test]
    fn a_switch_game_has_no_save_state_items_but_can_delete_save_data() {
        let mut game = world(1).2.remove(0);
        game.system = "switch".into();
        game.rel_path = "switch/Game.nro".into();
        use Item::*;
        let mut ctx = Ctx::empty();
        ctx.games_root = PathBuf::from("/nonexistent");
        assert_eq!(
            OptionsMenu::new(game, &ctx).items(),
            [Favorite, DeleteSaveData, ChooseArtwork, Rename, Hide, ShowFile],
            "swigino has no states: no Load save state, and no Resume State to skip"
        );
    }

    /// Fills Save State slots `slots` of `game`, each with a tiny screenshot.
    fn fill_slots(ctx: &Ctx, game: &GameRow, slots: &[usize]) {
        let states = StatePaths::new(&ctx.games_root, &game.system, Path::new(&game.rel_path));
        let thumb = Rgb {
            width: 1,
            height: 1,
            data: vec![0, 128, 255],
        };
        for &n in slots {
            let png = crate::session::states::encode_png(&thumb);
            crate::session::states::write_slot(&states.slot(n), b"state", &states.thumb(n), png).unwrap();
        }
    }

    fn click(menu: &mut OptionsMenu, ctx: &mut Ctx, (x, y): (f32, f32)) -> Transition {
        menu.handle(Input::Pointer(Pointer::Click { x, y }), ctx)
    }

    /// Ticks `menu` until its slots are read, as the app does every frame.
    fn wait_for_slots(menu: &mut OptionsMenu, ctx: &mut Ctx) {
        for _ in 0..5000 {
            menu.tick(ctx);
            if !menu.busy() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        panic!("the slots were never read");
    }

    /// Opening the menu decodes no screenshot (NFR-3): the slot picker reads them on a thread,
    /// and its input is handled meanwhile.
    #[test]
    fn slot_screenshots_are_read_off_the_ui_thread_once_the_slot_picker_opens() {
        let (_dir, mut ctx, games) = world(1);
        fill_slots(&ctx, &games[0], &[2, 3]);
        let mut menu = OptionsMenu::new(games[0].clone(), &ctx);
        assert_eq!(menu.filled(), 2, "the count needs no screenshot");
        assert!(menu.slots.is_empty() && menu.uploads.is_empty() && !menu.busy());
        act(&mut menu, &mut ctx, Action::Down);
        act(&mut menu, &mut ctx, Action::Confirm);
        assert_eq!((menu.view(), menu.picked()), (View::Load, 1));
        act(&mut menu, &mut ctx, Action::Down);
        assert_eq!(menu.picked(), 2, "input is handled while reading");
        wait_for_slots(&mut menu, &mut ctx);
        let uploads: Vec<_> = menu.uploads.iter().map(|(i, t)| (*i, t.is_some())).collect();
        assert_eq!(uploads, [(0, false), (1, true), (2, true)]);
    }

    #[test]
    fn load_save_state_cant_be_chosen_without_a_filled_slot() {
        let (_dir, mut ctx, games) = world(1);
        let mut menu = OptionsMenu::new(games[0].clone(), &ctx);
        assert!(!menu.enabled(Item::LoadSaveState));
        menu.panel = PANEL;
        menu.item_hits = vec![(Rect::new(PANEL.x, 338.0, 100.0, 72.0), 1)];
        assert!(matches!(
            click(&mut menu, &mut ctx, (PANEL.x + 1.0, 340.0)),
            Transition::None
        ));
        assert_eq!(menu.view(), View::List, "no slot picker opens");

        fill_slots(&ctx, &games[0], &[3]);
        let menu = OptionsMenu::new(games[0].clone(), &ctx);
        assert!(menu.enabled(Item::LoadSaveState), "one filled slot is enough");
    }

    #[test]
    fn the_slot_picker_lists_the_filled_slots_and_skips_the_empty_one() {
        let (_dir, mut ctx, games) = world(1);
        fill_slots(&ctx, &games[0], &[1, 3]);
        let mut menu = OptionsMenu::new(games[0].clone(), &ctx);
        act(&mut menu, &mut ctx, Action::Down);
        assert_eq!(menu.focused(), Item::LoadSaveState);
        assert!(matches!(
            act(&mut menu, &mut ctx, Action::Confirm),
            Transition::None
        ));
        assert_eq!((menu.view(), menu.picked()), (View::Load, 0));
        assert_eq!(menu.hints()[0], Hint::new(&[Action::Confirm], "Load"));
        wait_for_slots(&mut menu, &mut ctx);
        let shown: Vec<_> = menu
            .slots
            .iter()
            .map(|s| s.as_ref().map(|s| s.has_thumb))
            .collect();
        assert_eq!(
            shown,
            [Some(true), None, Some(true)],
            "slots 1 and 3, with screenshots"
        );
        assert!(menu.slots[0].as_ref().unwrap().when.starts_with("Today, "));
        let uploads: Vec<_> = menu.uploads.iter().map(|(i, t)| (*i, t.is_some())).collect();
        assert_eq!(uploads, [(0, true), (1, false), (2, true)]);

        act(&mut menu, &mut ctx, Action::Down);
        assert_eq!(menu.picked(), 2, "the empty slot 2 is skipped");
        act(&mut menu, &mut ctx, Action::Down);
        assert_eq!(menu.picked(), 2, "and focus stops at the end");
        act(&mut menu, &mut ctx, Action::Up);
        assert_eq!(menu.picked(), 0);

        // The empty slot takes neither the pointer's focus nor a click.
        menu.panel = PANEL;
        menu.pick_hits = vec![(Rect::new(PANEL.x, 466.0, 100.0, 160.0), 1)];
        let at = (PANEL.x + 1.0, 470.0);
        menu.handle(Input::Pointer(Pointer::Move { x: at.0, y: at.1 }), &mut ctx);
        assert_eq!(menu.picked(), 0);
        assert!(matches!(click(&mut menu, &mut ctx, at), Transition::None));
        assert_eq!(menu.view(), View::Load);
        assert!(ctx.play.is_none(), "nothing to load");
    }

    /// A Ctx whose snes Core is installed, so playing an snes Game asks `app.rs` to start it.
    fn install_snes_core(ctx: &mut Ctx, dir: &Path) {
        ctx.data_dir = dir.join("data");
        let core = crate::cores::for_system(systems::by_id("snes").unwrap()).unwrap();
        let path = crate::cores::installed_path(&ctx.data_dir, core);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b"").unwrap();
    }

    #[test]
    fn choosing_slot_2_asks_to_play_the_game_from_slot_2_and_closes_the_menu() {
        let (dir, mut ctx, games) = world(1);
        install_snes_core(&mut ctx, dir.path());
        fill_slots(&ctx, &games[0], &[2]);
        let mut menu = OptionsMenu::new(games[0].clone(), &ctx);
        act(&mut menu, &mut ctx, Action::Down);
        act(&mut menu, &mut ctx, Action::Confirm);
        assert_eq!(menu.picked(), 1, "focus starts on the first filled slot");
        assert!(matches!(
            act(&mut menu, &mut ctx, Action::Confirm),
            Transition::Pop
        ));
        let want = Play {
            game: games[0].clone(),
            start: Start::Slot(2),
        };
        assert_eq!(ctx.play.take(), Some(want.clone()));

        // A click on the slot does the same.
        let mut menu = OptionsMenu::new(games[0].clone(), &ctx);
        act(&mut menu, &mut ctx, Action::Down);
        act(&mut menu, &mut ctx, Action::Confirm);
        menu.panel = PANEL;
        menu.pick_hits = vec![(Rect::new(PANEL.x, 466.0, 100.0, 160.0), 1)];
        assert!(matches!(
            click(&mut menu, &mut ctx, (PANEL.x + 1.0, 470.0)),
            Transition::Pop
        ));
        assert_eq!(ctx.play.take(), Some(want));
    }

    #[test]
    fn choosing_a_slot_before_the_core_is_downloaded_puts_the_download_in_the_menus_place() {
        let (dir, mut ctx, games) = world(1);
        ctx.data_dir = dir.path().join("data");
        ctx.start_download = Box::new(crate::cores::testing::spawn_failing);
        fill_slots(&ctx, &games[0], &[1]);
        let mut menu = OptionsMenu::new(games[0].clone(), &ctx);
        act(&mut menu, &mut ctx, Action::Down);
        act(&mut menu, &mut ctx, Action::Confirm);
        assert!(matches!(
            act(&mut menu, &mut ctx, Action::Confirm),
            Transition::Replace(_)
        ));
        assert!(ctx.play.is_none(), "the download plays it once done");
    }

    #[test]
    fn back_from_the_slot_picker_returns_to_the_list_unchanged() {
        let (dir, mut ctx, games) = world(1);
        install_snes_core(&mut ctx, dir.path());
        fill_slots(&ctx, &games[0], &[1, 2]);
        let mut menu = OptionsMenu::new(games[0].clone(), &ctx);
        act(&mut menu, &mut ctx, Action::Down);
        act(&mut menu, &mut ctx, Action::Confirm);
        act(&mut menu, &mut ctx, Action::Down);
        let revision = ctx.revision;
        let outside = Input::Pointer(Pointer::Click { x: 10.0, y: 10.0 });
        assert!(matches!(menu.handle(outside, &mut ctx), Transition::None));
        assert_eq!(menu.view(), View::Load, "a click outside keeps the picker");
        assert!(matches!(act(&mut menu, &mut ctx, Action::Back), Transition::None));
        assert_eq!(menu.view(), View::List, "Back returns to the list");
        assert_eq!(menu.focused(), Item::LoadSaveState);
        assert_eq!(menu.hints()[0], Hint::new(&[Action::Confirm], "Choose"));
        assert!(matches!(
            menu.handle(Input::Pointer(Pointer::Back), &mut ctx),
            Transition::Pop
        ));
        assert!(ctx.play.is_none() && ctx.launch.is_none());
        assert_eq!(ctx.revision, revision);
    }

    #[test]
    fn start_from_power_on_asks_to_play_the_game_from_power_on_and_closes_the_menu() {
        let (dir, mut ctx, games) = world(1);
        install_snes_core(&mut ctx, dir.path());
        let mut menu = OptionsMenu::new(games[0].clone(), &ctx);
        assert!(menu.enabled(Item::StartFromPowerOn), "even with no save data");
        act(&mut menu, &mut ctx, Action::Down);
        assert_eq!(menu.focused(), Item::StartFromPowerOn);
        assert!(matches!(
            act(&mut menu, &mut ctx, Action::Confirm),
            Transition::Pop
        ));
        let want = Play {
            game: games[0].clone(),
            start: Start::PowerOn,
        };
        assert_eq!(ctx.play.take(), Some(want));
    }

    /// Writes a dummy Resume State and In-game Save for `game`, as asked.
    fn write_saves(ctx: &Ctx, game: &GameRow, resume: bool, srm: bool) {
        let rel = Path::new(&game.rel_path);
        if resume {
            let states = StatePaths::new(&ctx.games_root, &game.system, rel);
            saves::write(&states.resume(), b"resume").unwrap();
        }
        if srm {
            saves::write(&saves::srm_path(&ctx.games_root, &game.system, rel), b"srm").unwrap();
        }
    }

    /// Opens the delete view from the list.
    fn open_delete(menu: &mut OptionsMenu, ctx: &mut Ctx) {
        while menu.focused() != Item::DeleteSaveData {
            act(menu, ctx, Action::Down);
        }
        assert!(matches!(act(menu, ctx, Action::Confirm), Transition::None));
        assert_eq!(menu.view(), View::Delete);
    }

    fn delete_subs(menu: &OptionsMenu) -> Vec<Option<String>> {
        DELETE_ROWS.iter().map(|&w| menu.delete_sub(w)).collect()
    }

    fn pickable_rows(menu: &OptionsMenu) -> Vec<bool> {
        (0..DELETE_ROWS.len()).map(|i| menu.pickable(i)).collect()
    }

    /// Chooses the focused delete view row and answers its confirmation, Delete when `yes`, else
    /// Cancel. Returns the confirmation's title and the menu's next tick. Delete is focused by
    /// default (hold mode), so `yes` holds Confirm the full second rather than tapping it.
    fn answer(menu: &mut OptionsMenu, ctx: &mut Ctx, yes: bool) -> (String, Transition) {
        let Transition::Push(mut confirm) = act(menu, ctx, Action::Confirm) else {
            panic!("expected a confirmation");
        };
        let title = confirm.title().to_owned();
        let closes = if yes {
            // Arms the hold: the dialog just opened, so Confirm isn't held yet in this test.
            confirm.tick(ctx);
            // Starts the hold at the current tick, then lets the full second pass.
            ctx.confirm_held = true;
            confirm.tick(ctx);
            ctx.ticks += crate::screens::confirm::HOLD_MS;
            let closes = confirm.tick(ctx);
            ctx.confirm_held = false;
            closes
        } else {
            // Delete is focused by default in hold mode; Left moves to Cancel.
            confirm.handle(Input::Action(Action::Left), ctx);
            confirm.handle(Input::Action(Action::Confirm), ctx)
        };
        assert!(matches!(closes, Transition::Pop));
        (title, menu.tick(ctx))
    }

    /// Every file under the Games Root.
    fn files(ctx: &Ctx) -> Vec<PathBuf> {
        let mut all: Vec<_> = walkdir::WalkDir::new(&ctx.games_root)
            .into_iter()
            .map(|e| e.unwrap().into_path())
            .filter(|p| p.is_file())
            .collect();
        all.sort();
        all
    }

    #[test]
    fn delete_save_data_is_enabled_by_any_save_data() {
        type Fill = fn(&Ctx, &GameRow);
        let cases: [(&str, Fill); 3] = [
            ("a Resume State", |ctx, g| write_saves(ctx, g, true, false)),
            ("a Save State", |ctx, g| fill_slots(ctx, g, &[2])),
            ("an In-game Save", |ctx, g| write_saves(ctx, g, false, true)),
        ];
        for (what, fill) in cases {
            let (_dir, ctx, games) = world(1);
            let menu = OptionsMenu::new(games[0].clone(), &ctx);
            assert!(!menu.enabled(Item::DeleteSaveData), "nothing yet");
            fill(&ctx, &games[0]);
            let menu = OptionsMenu::new(games[0].clone(), &ctx);
            assert!(menu.enabled(Item::DeleteSaveData), "{what}");
        }
    }

    #[test]
    fn the_delete_view_dims_and_skips_what_the_game_has_none_of() {
        let (_dir, mut ctx, games) = world(1);
        write_saves(&ctx, &games[0], true, false);
        fill_slots(&ctx, &games[0], &[1, 3]);
        let mut menu = OptionsMenu::new(games[0].clone(), &ctx);
        open_delete(&mut menu, &mut ctx);
        assert_eq!(menu.hints()[0], Hint::new(&[Action::Confirm], "Delete"));
        let subs = delete_subs(&menu);
        assert!(subs[0].as_deref().unwrap().starts_with("Today, "), "{subs:?}");
        assert_eq!(subs[1..], [Some("2 of 3".into()), Some("None".into()), None]);
        assert_eq!(pickable_rows(&menu), [true, true, false, true], "no In-game Save");
        assert_eq!(menu.picked(), 0);
        act(&mut menu, &mut ctx, Action::Down);
        act(&mut menu, &mut ctx, Action::Down);
        assert_eq!(menu.picked(), 3, "the In-game Save is skipped");

        // Neither the pointer nor a click takes the dimmed row.
        menu.panel = PANEL;
        menu.pick_hits = vec![(Rect::new(PANEL.x, 514.0, 100.0, 100.0), 2)];
        let at = (PANEL.x + 1.0, 520.0);
        menu.handle(Input::Pointer(Pointer::Move { x: at.0, y: at.1 }), &mut ctx);
        assert_eq!(menu.picked(), 3);
        assert!(matches!(click(&mut menu, &mut ctx, at), Transition::None));

        assert!(matches!(act(&mut menu, &mut ctx, Action::Back), Transition::None));
        assert_eq!(menu.view(), View::List, "Back returns to the list");
        assert_eq!(menu.focused(), Item::DeleteSaveData);
    }

    #[test]
    fn cancelling_a_delete_deletes_nothing() {
        let (_dir, mut ctx, games) = world(1);
        write_saves(&ctx, &games[0], true, true);
        fill_slots(&ctx, &games[0], &[1]);
        let before = files(&ctx);
        assert_eq!(before.len(), 4);
        let revision = ctx.revision;
        let mut menu = OptionsMenu::new(games[0].clone(), &ctx);
        open_delete(&mut menu, &mut ctx);
        for row in 0..DELETE_ROWS.len() {
            menu.pick = row;
            assert!(matches!(answer(&mut menu, &mut ctx, false).1, Transition::None));
            assert_eq!(files(&ctx), before, "row {row}");
            assert_eq!(menu.view(), View::Delete);
        }
        assert_eq!(ctx.revision, revision);
    }

    #[test]
    fn deleting_the_save_states_shows_what_is_left() {
        let (_dir, mut ctx, games) = world(1);
        fill_slots(&ctx, &games[0], &[2]);
        let menu = OptionsMenu::new(games[0].clone(), &ctx);
        assert_eq!(
            menu.confirm_delete(SaveData::SaveStates).title(),
            "Delete the Save State?"
        );

        write_saves(&ctx, &games[0], true, false);
        fill_slots(&ctx, &games[0], &[1, 3]);
        let mut menu = OptionsMenu::new(games[0].clone(), &ctx);
        open_delete(&mut menu, &mut ctx);
        act(&mut menu, &mut ctx, Action::Down);
        let revision = ctx.revision;
        let (title, next) = answer(&mut menu, &mut ctx, true);
        assert_eq!(title, "Delete 3 Save States?");
        assert!(matches!(next, Transition::None));
        assert!(ctx.revision > revision, "the Details Page reloads its count");
        let states = StatePaths::new(&ctx.games_root, "snes", Path::new(&games[0].rel_path));
        assert_eq!(files(&ctx), [states.resume()]);

        assert_eq!(menu.view(), View::Delete, "the Resume State is left");
        assert_eq!(delete_subs(&menu)[1].as_deref(), Some("None"));
        assert_eq!(pickable_rows(&menu), [true, false, false, true]);
        assert_eq!(menu.picked(), 0, "focus leaves the emptied row");
        assert!(!menu.enabled(Item::LoadSaveState));
        assert_eq!(menu.uploads.len(), SLOTS, "the slot screenshots are forgotten");
    }

    #[test]
    fn the_confirmation_warns_when_a_same_stem_game_in_the_folder_shares_the_save_files() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = Ctx::empty();
        ctx.games_root = dir.path().join("Games");
        let found = |rel: &str, title: &str| FoundGame {
            system: "snes",
            rel_path: rel.into(),
            title: title.into(),
        };
        let found = [
            found("snes/Zelda.sfc", "Zelda"),
            found("snes/Zelda.smc", "Zelda (Hack)"),
            found("snes/hacks/Zelda.sfc", "Zelda (Elsewhere)"),
            found("snes/Mario.sfc", "Mario"),
        ];
        ctx.library.sync_system("snes", &found, 0).unwrap();
        let games = ctx.library.system_games("snes", SortOrder::AZ).unwrap();
        let by = |title: &str| games.iter().find(|g| g.title == title).unwrap().clone();

        let menu = OptionsMenu::new(by("Zelda"), &ctx);
        for what in DELETE_ROWS {
            let body = menu.delete_body(what);
            assert!(
                body.ends_with("Zelda (Hack) shares these save files and loses them too."),
                "{what:?}: {body}"
            );
            assert!(!body.contains("Elsewhere"), "another folder has other save files");
        }
        let menu = OptionsMenu::new(by("Mario"), &ctx);
        for what in DELETE_ROWS {
            assert!(!menu.delete_body(what).contains("shares"), "{what:?}");
        }
        // A hidden sibling loses them too, so it is named as well.
        ctx.library.hide_game(by("Zelda (Hack)").id).unwrap();
        let menu = OptionsMenu::new(by("Zelda"), &ctx);
        let body = menu.delete_body(SaveData::Everything);
        assert!(
            body.ends_with("Zelda (Hack) shares these save files and loses them too."),
            "{body}"
        );
    }

    #[test]
    fn a_slot_screenshot_without_its_save_state_is_deleted_too() {
        let (_dir, mut ctx, games) = world(1);
        fill_slots(&ctx, &games[0], &[1, 2]);
        let states = StatePaths::new(&ctx.games_root, "snes", Path::new(&games[0].rel_path));
        fs::remove_file(states.slot(2)).unwrap();
        fs::remove_file(states.slot(1)).unwrap();
        assert!(states.thumb(1).is_file() && states.thumb(2).is_file());

        let mut menu = OptionsMenu::new(games[0].clone(), &ctx);
        assert!(
            menu.enabled(Item::DeleteSaveData),
            "a lone screenshot is left to delete"
        );
        open_delete(&mut menu, &mut ctx);
        assert_eq!(delete_subs(&menu)[1].as_deref(), Some("2 of 3"));
        let (title, _) = answer(&mut menu, &mut ctx, true);
        assert_eq!(title, "Delete 2 Save States?");
        assert_eq!(files(&ctx), Vec::<PathBuf>::new());
        assert_eq!(menu.view(), View::List, "nothing is left to delete");
    }

    #[test]
    fn deleting_everything_returns_to_the_list() {
        let (_dir, mut ctx, games) = world(1);
        write_saves(&ctx, &games[0], true, true);
        fill_slots(&ctx, &games[0], &[1, 2, 3]);
        let mut menu = OptionsMenu::new(games[0].clone(), &ctx);
        open_delete(&mut menu, &mut ctx);
        for _ in 0..3 {
            act(&mut menu, &mut ctx, Action::Down);
        }
        let (title, next) = answer(&mut menu, &mut ctx, true);
        assert_eq!(title, "Delete all save data?");
        assert!(matches!(next, Transition::None));
        assert_eq!(files(&ctx), Vec::<PathBuf>::new());
        assert_eq!(menu.view(), View::List, "nothing is left to delete");
        assert!(!menu.enabled(Item::DeleteSaveData));
        assert_eq!(
            menu.focused(),
            Item::StartFromPowerOn,
            "focus leaves the disabled item"
        );
    }

    #[test]
    fn a_core_that_keeps_its_own_saves_offers_no_in_game_save_and_everything_says_they_stay() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = Ctx::empty();
        ctx.games_root = dir.path().join("Games");
        let found = [FoundGame {
            system: "psp",
            rel_path: "psp/G.iso".into(),
            title: "G".into(),
        }];
        ctx.library.sync_system("psp", &found, 0).unwrap();
        let game = ctx.library.system_games("psp", SortOrder::AZ).unwrap().remove(0);
        // A stray `.srm`, which PPSSPP never reads.
        write_saves(&ctx, &game, true, true);
        let mut menu = OptionsMenu::new(game, &ctx);
        open_delete(&mut menu, &mut ctx);
        assert_eq!(pickable_rows(&menu), [true, false, false, true]);
        assert_eq!(delete_subs(&menu)[2].as_deref(), Some("Kept by PPSSPP"));
        assert!(
            menu.delete_body(SaveData::Everything)
                .contains("In-game Saves stay")
        );
    }

    #[test]
    fn a_core_that_keeps_a_file_per_game_offers_it_as_the_in_game_save() {
        let (_dir, mut ctx, games) = world(1);
        let core: &'static CoreInfo = Box::leak(Box::new(CoreInfo {
            name: "Card Core",
            saves: InGameSaves::PerGame { extension: "ps2" },
            ..cores::MESEN
        }));
        // The Resume State, and a stray `.srm` this Core never reads.
        write_saves(&ctx, &games[0], true, true);
        let card = ctx.games_root.join("saves/snes/G0.ps2");
        let mut menu = OptionsMenu::with_core(games[0].clone(), &ctx, Some(core));
        open_delete(&mut menu, &mut ctx);
        assert_eq!(pickable_rows(&menu), [true, false, false, true], "no card yet");
        assert_eq!(delete_subs(&menu)[2].as_deref(), Some("None"));

        saves::write(&card, b"card").unwrap();
        let mut menu = OptionsMenu::with_core(games[0].clone(), &ctx, Some(core));
        open_delete(&mut menu, &mut ctx);
        assert_eq!(pickable_rows(&menu), [true, false, true, true]);
        let sub = delete_subs(&menu)[2].clone().unwrap();
        assert!(sub != "None" && !sub.starts_with("Kept by"), "{sub}");
        menu.pick = 2;
        let (title, _) = answer(&mut menu, &mut ctx, true);
        assert_eq!(title, "Delete the In-game Save?");
        assert!(!card.exists(), "the card is the In-game Save");
        let rel = Path::new(&games[0].rel_path);
        assert!(!StatePaths::new(&ctx.games_root, "snes", rel).resume().exists());
        assert!(
            saves::srm_path(&ctx.games_root, "snes", rel).exists(),
            "not this Core's"
        );
    }

    /// Two Games of the same System and the Core they share: `core` keeps one file per Game file
    /// stem (FR-EMB-15), so a card shared by stem.
    fn per_game_core() -> &'static CoreInfo {
        Box::leak(Box::new(CoreInfo {
            name: "Card Core",
            saves: InGameSaves::PerGame { extension: "ps2" },
            ..cores::MESEN
        }))
    }

    #[test]
    fn a_game_sharing_its_per_game_save_with_another_cant_delete_it_alone_and_everything_keeps_it() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = Ctx::empty();
        ctx.games_root = dir.path().join("Games");
        let found = [
            FoundGame {
                system: "snes",
                rel_path: "snes/USA/Game.sfc".into(),
                title: "Game (USA)".into(),
            },
            FoundGame {
                system: "snes",
                rel_path: "snes/Europe/Game.sfc".into(),
                title: "Game (Europe)".into(),
            },
        ];
        ctx.library.sync_system("snes", &found, 0).unwrap();
        let games = ctx.library.system_games("snes", SortOrder::AZ).unwrap();
        let core = per_game_core();
        let card = ctx.games_root.join("saves/snes/Game.ps2");
        saves::write(&card, b"card").unwrap();
        write_saves(&ctx, &games[0], true, false);

        let mut menu = OptionsMenu::with_core(games[0].clone(), &ctx, Some(core));
        open_delete(&mut menu, &mut ctx);
        assert_eq!(
            delete_subs(&menu)[2].as_deref(),
            Some("Shared with Game (USA)"),
            "games[0] is \"Game (Europe)\" (AZ order), games[1] \"Game (USA)\""
        );
        assert_eq!(
            pickable_rows(&menu),
            [true, false, false, true],
            "the shared In-game Save can't be chosen on its own"
        );

        for _ in 0..3 {
            act(&mut menu, &mut ctx, Action::Down);
        }
        let (title, _) = answer(&mut menu, &mut ctx, true);
        assert_eq!(title, "Delete all save data?");
        assert!(card.exists(), "Everything leaves the shared card");
        assert!(
            !StatePaths::new(&ctx.games_root, "snes", Path::new(&games[0].rel_path))
                .resume()
                .exists(),
            "the Resume State is still deleted"
        );
    }

    #[test]
    fn a_game_with_a_unique_per_game_save_stem_still_deletes_it() {
        let (_dir, mut ctx, games) = world(2);
        let core = per_game_core();
        let card = ctx.games_root.join("saves/snes/G0.ps2");
        saves::write(&card, b"card").unwrap();

        let mut menu = OptionsMenu::with_core(games[0].clone(), &ctx, Some(core));
        open_delete(&mut menu, &mut ctx);
        let sub = delete_subs(&menu)[2].clone().unwrap();
        assert!(sub != "None" && !sub.starts_with("Shared with"), "{sub}");
        assert_eq!(pickable_rows(&menu), [false, false, true, true]);
        menu.pick = 2;
        let (title, _) = answer(&mut menu, &mut ctx, true);
        assert_eq!(title, "Delete the In-game Save?");
        assert!(!card.exists(), "no other Game shares its stem");
    }

    #[test]
    fn deleting_the_in_game_save_takes_the_resume_state_and_a_failure_says_so() {
        let (_dir, mut ctx, games) = world(1);
        write_saves(&ctx, &games[0], true, true);
        fill_slots(&ctx, &games[0], &[1]);
        let mut menu = OptionsMenu::new(games[0].clone(), &ctx);
        open_delete(&mut menu, &mut ctx);
        menu.pick = 2;
        let (title, _) = answer(&mut menu, &mut ctx, true);
        assert_eq!(title, "Delete the In-game Save?");
        assert_eq!(pickable_rows(&menu), [false, true, false, true]);
        assert_eq!(menu.picked(), 1);

        // A folder where the Resume State goes can't be deleted as a file.
        let rel = Path::new(&games[0].rel_path);
        let states = StatePaths::new(&ctx.games_root, "snes", rel);
        std::fs::create_dir(states.resume()).unwrap();
        write_saves(&ctx, &games[0], false, true);
        let mut menu = OptionsMenu::new(games[0].clone(), &ctx);
        open_delete(&mut menu, &mut ctx);
        menu.pick = 2;
        match answer(&mut menu, &mut ctx, true).1 {
            Transition::Push(message) => assert_eq!(message.title(), "Couldn't delete save data"),
            _ => panic!("expected a message"),
        }
        assert!(
            saves::srm_path(&ctx.games_root, "snes", rel).exists(),
            "kept with the Resume State"
        );
    }

    #[test]
    fn hide_hides_the_game_and_unfavorites_it() {
        let (_dir, mut ctx, games) = world(2);
        ctx.library.set_favorite(games[0].id, true, 0).unwrap();
        let mut menu = OptionsMenu::new(fresh(&ctx, &games[0]), &ctx);
        for _ in 0..4 {
            act(&mut menu, &mut ctx, Action::Down);
        }
        assert_eq!(menu.focused(), Item::Hide);
        let revision = ctx.revision;
        assert!(matches!(
            act(&mut menu, &mut ctx, Action::Confirm),
            Transition::Pop
        ));
        assert!(ctx.revision > revision);
        assert_eq!(ctx.library.game(games[0].id).unwrap(), None);
        let left = ctx.library.system_games("snes", SortOrder::AZ).unwrap();
        assert_eq!(left.iter().map(|g| g.id).collect::<Vec<_>>(), [games[1].id]);
        assert_eq!(ctx.library.shelf_count(Shelf::Favorites).unwrap(), 0);
    }

    #[test]
    fn show_file_asks_for_the_games_file_and_a_folder_game_for_its_folder() {
        let (_dir, mut ctx, games) = world(1);
        let mut menu = OptionsMenu::new(games[0].clone(), &ctx);
        for _ in 0..5 {
            act(&mut menu, &mut ctx, Action::Down);
        }
        assert_eq!(menu.focused(), Item::ShowFile);
        let revision = ctx.revision;
        assert!(matches!(
            act(&mut menu, &mut ctx, Action::Confirm),
            Transition::Pop
        ));
        assert_eq!(
            ctx.show_file_request.take(),
            Some(ctx.games_root.join("snes/G0.sfc"))
        );
        assert_eq!(ctx.revision, revision, "nothing to reload");

        let folder = ctx.games_root.join("ps3/Demon's Souls");
        std::fs::create_dir_all(folder.join("PS3_GAME")).unwrap();
        ctx.scan_all(0).unwrap();
        let game = ctx.library.system_games("ps3", SortOrder::AZ).unwrap().remove(0);
        let mut menu = OptionsMenu::new(game, &ctx);
        let at = (PANEL.x + 10.0, 600.0);
        menu.panel = PANEL;
        menu.item_hits = vec![(Rect::new(PANEL.x, 590.0, 100.0, 50.0), menu.items().len() - 1)];
        menu.handle(Input::Pointer(Pointer::Click { x: at.0, y: at.1 }), &mut ctx);
        assert_eq!(ctx.show_file_request, Some(folder));
    }

    #[test]
    fn back_or_a_click_outside_the_panel_closes_the_menu_and_changes_nothing() {
        let (_dir, mut ctx, games) = world(1);
        let mut menu = OptionsMenu::new(games[0].clone(), &ctx);
        let revision = ctx.revision;
        assert!(matches!(act(&mut menu, &mut ctx, Action::Back), Transition::Pop));
        let outside = Input::Pointer(Pointer::Click {
            x: PANEL.x - 1.0,
            y: 10.0,
        });
        assert!(matches!(menu.handle(outside, &mut ctx), Transition::Pop));
        assert_eq!(ctx.revision, revision);
        assert!(!fresh(&ctx, &games[0]).favorite);
    }

    /// A world of one Game whose file exists on disk with a few bytes, and a menu for it with
    /// the rename view open.
    fn renaming() -> (tempfile::TempDir, Ctx, GameRow, OptionsMenu) {
        let (dir, mut ctx, games) = world(1);
        let snes = ctx.games_root.join("snes");
        std::fs::create_dir_all(&snes).unwrap();
        std::fs::write(snes.join("G0.sfc"), b"not a game").unwrap();
        let mut menu = OptionsMenu::new(games[0].clone(), &ctx);
        for _ in 0..3 {
            act(&mut menu, &mut ctx, Action::Down);
        }
        assert_eq!(menu.focused(), Item::Rename);
        assert!(matches!(
            act(&mut menu, &mut ctx, Action::Confirm),
            Transition::None
        ));
        assert_eq!(menu.view(), View::Rename);
        assert!(menu.text_input(), "the field takes typed text");
        assert_eq!(
            menu.entry.as_ref().unwrap().text(),
            "G0",
            "it starts as the Display Title"
        );
        (dir, ctx, games[0].clone(), menu)
    }

    fn type_in(menu: &mut OptionsMenu, ctx: &mut Ctx, text: &str) {
        for ch in text.chars() {
            menu.handle(Input::Text(TextInput::Char(ch)), ctx);
        }
    }

    /// The file is where it was, with the same name and bytes, alone in its folder.
    fn file_untouched(ctx: &Ctx) {
        let snes = ctx.games_root.join("snes");
        let names: Vec<_> = std::fs::read_dir(&snes)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        assert_eq!(names, ["G0.sfc"]);
        assert_eq!(std::fs::read(snes.join("G0.sfc")).unwrap(), b"not a game");
    }

    #[test]
    fn rename_with_the_on_screen_keyboard_changes_the_display_title_not_the_file() {
        let (_dir, mut ctx, game, mut menu) = renaming();
        let revision = ctx.revision;
        use Action::*;
        // Y erases "G0"; Shift, m, k, then X for a space and + to save.
        let steps = [
            Options, Options, Down, Down, Confirm, Right, Right, Right, Right, Right, Right, Right, Confirm,
            Up, Left, Confirm, Sort,
        ];
        for step in steps {
            assert!(
                matches!(act(&mut menu, &mut ctx, step), Transition::None),
                "{step:?}"
            );
        }
        assert_eq!(menu.entry.as_ref().unwrap().text(), "Mk ");
        assert!(
            matches!(act(&mut menu, &mut ctx, Start), Transition::Pop),
            "saving closes the menu"
        );
        assert_eq!(fresh(&ctx, &game).title, "Mk", "trimmed");
        assert!(ctx.revision > revision, "screens reload");
        file_untouched(&ctx);
    }

    #[test]
    fn rename_by_typing_and_saving_with_enter() {
        let (_dir, mut ctx, game, mut menu) = renaming();
        menu.handle(Input::Text(TextInput::Backspace), &mut ctx);
        menu.handle(Input::Text(TextInput::Backspace), &mut ctx);
        type_in(&mut menu, &mut ctx, "  Pokémon Sapphire ");
        assert!(matches!(act(&mut menu, &mut ctx, Action::Start), Transition::Pop));
        assert_eq!(fresh(&ctx, &game).title, "Pokémon Sapphire");
        file_untouched(&ctx);
    }

    #[test]
    fn an_empty_name_or_the_cleaned_up_title_undoes_the_rename() {
        for typed in ["", "   ", " G0 "] {
            let (_dir, mut ctx, game, _) = renaming();
            ctx.library.rename(game.id, Some("Mine".into())).unwrap();
            let mut menu = OptionsMenu::new(fresh(&ctx, &game), &ctx);
            for _ in 0..3 {
                act(&mut menu, &mut ctx, Action::Down);
            }
            act(&mut menu, &mut ctx, Action::Confirm);
            for _ in 0.."Mine".len() {
                act(&mut menu, &mut ctx, Action::Options);
            }
            type_in(&mut menu, &mut ctx, typed);
            assert!(matches!(act(&mut menu, &mut ctx, Action::Start), Transition::Pop));
            assert_eq!(fresh(&ctx, &game).title, "G0", "{typed:?}");
            // Undone, not stored as "G0": a new cleaned-up title shows.
            let found = [FoundGame {
                system: "snes",
                rel_path: "snes/G0.sfc".into(),
                title: "G0 Deluxe".into(),
            }];
            ctx.library.sync_system("snes", &found, 0).unwrap();
            assert_eq!(fresh(&ctx, &game).title, "G0 Deluxe", "{typed:?}");
        }
    }

    #[test]
    fn cancelling_a_rename_changes_nothing() {
        let (_dir, mut ctx, game, mut menu) = renaming();
        let revision = ctx.revision;
        type_in(&mut menu, &mut ctx, "xyz");
        act(&mut menu, &mut ctx, Action::Confirm);
        assert!(matches!(act(&mut menu, &mut ctx, Action::Back), Transition::None));
        assert_eq!(menu.view(), View::List, "B goes back to the list");
        assert!(!menu.text_input());
        assert_eq!(menu.focused(), Item::Rename);
        assert!(matches!(
            act(&mut menu, &mut ctx, Action::Confirm),
            Transition::None
        ));
        assert_eq!(
            menu.entry.as_ref().unwrap().text(),
            "G0",
            "a new rename starts over"
        );
        assert!(matches!(
            menu.handle(Input::Pointer(Pointer::Back), &mut ctx),
            Transition::None
        ));
        assert!(matches!(act(&mut menu, &mut ctx, Action::Back), Transition::Pop));
        assert_eq!(fresh(&ctx, &game).title, "G0");
        assert_eq!(ctx.revision, revision);
        file_untouched(&ctx);
    }

    #[test]
    fn typed_qefs_and_space_reach_the_field_and_switch_no_tab() {
        use crate::ui::controls::{ControlEvent, Controls};
        use crate::ui::nav::{Flow, Hits, Nav};
        use sdl3::keyboard::Keycode;
        let (_dir, mut ctx, game, menu) = renaming();
        let mut nav = Nav::with_tabs(vec![
            ("Home", Box::new(OptionsMenu::new(game.clone(), &ctx))),
            ("Consoles", Box::new(OptionsMenu::new(game.clone(), &ctx))),
        ]);
        nav.push(Box::new(menu));
        let mut controls = Controls::new(InputKind::Keyboard);
        controls.text = nav.top().text_input();
        let mut inputs = Vec::new();
        for key in [Keycode::Q, Keycode::E, Keycode::F, Keycode::S, Keycode::Space] {
            let down = ControlEvent::KeyDown {
                key,
                repeat: false,
                ctrl: false,
                shift: false,
            };
            controls.handle(0, down, &mut inputs);
            controls.handle(1, ControlEvent::KeyUp { key }, &mut inputs);
        }
        controls.typed("qefs ", &mut inputs);
        controls.handle(
            2,
            ControlEvent::KeyDown {
                key: Keycode::Return,
                repeat: false,
                ctrl: false,
                shift: false,
            },
            &mut inputs,
        );
        for input in inputs {
            assert_eq!(nav.handle(input, &Hits::default(), &mut ctx), Flow::Continue);
            assert_eq!(nav.active_tab(), 0, "{input:?} switched tabs");
        }
        assert_eq!(nav.depth(), 1, "Enter saved and closed the menu");
        assert_eq!(
            fresh(&ctx, &game).title,
            "G0qefs",
            "no Options, Sort or Confirm changed the text"
        );
    }

    /// A Wii Game's Options Menu has a Controller row after Delete save data, showing the Wii
    /// Remote and Nunchuk until changed; Left, Right, Confirm or a click switch it and store it for
    /// that Game alone, and the menu stays open. A GameCube or SNES Game has no such row (FR-NEW-3).
    #[test]
    fn only_a_wii_game_has_a_controller_row_and_changing_it_stores_it() {
        let (_dir, mut ctx, snes) = world(1);
        let mut games = |system: &'static str, titles: &[&str]| {
            let found: Vec<_> = titles
                .iter()
                .map(|t| FoundGame {
                    system,
                    rel_path: format!("{system}/{t}.iso"),
                    title: (*t).to_owned(),
                })
                .collect();
            ctx.library.sync_system(system, &found, 0).unwrap();
            ctx.library.system_games(system, SortOrder::AZ).unwrap()
        };
        let wii = games("wii", &["Kart", "Other"]);
        let gc = games("gc", &["Cube"]);
        let (kart, other) = (&wii[0], &wii[1]);

        for game in [&snes[0], &gc[0]] {
            let menu = OptionsMenu::new(game.clone(), &ctx);
            assert!(!menu.items().contains(&Item::Controller), "{}", game.system);
            assert_eq!(menu.wii_controller(), None);
        }

        let mut menu = OptionsMenu::new(kart.clone(), &ctx);
        let at = |menu: &OptionsMenu, item| menu.items().iter().position(|&i| i == item);
        assert_eq!(
            at(&menu, Item::Controller),
            at(&menu, Item::DeleteSaveData).map(|i| i + 1)
        );
        assert_eq!(menu.wii_controller(), Some(WiiController::WiiRemoteAndNunchuk));
        // Load save state and Delete save data have nothing yet, so focus skips them.
        act(&mut menu, &mut ctx, Action::Down);
        act(&mut menu, &mut ctx, Action::Down);
        assert_eq!(menu.focused(), Item::Controller);
        assert_eq!(
            menu.hints()[0],
            Hint::new(&[Action::Left, Action::Right], "Change")
        );

        let stored = |ctx: &Ctx, game: &GameRow| ctx.library.wii_controller(game.id).unwrap();
        for (action, want) in [
            (Action::Right, WiiController::ClassicController),
            (Action::Left, WiiController::WiiRemoteAndNunchuk),
            (Action::Confirm, WiiController::ClassicController),
        ] {
            assert!(
                matches!(act(&mut menu, &mut ctx, action), Transition::None),
                "{action:?}"
            );
            assert_eq!(menu.wii_controller(), Some(want), "{action:?}");
            assert_eq!(stored(&ctx, kart), want, "{action:?}");
        }
        assert_eq!(menu.view(), View::List);
        assert_eq!(stored(&ctx, other), WiiController::WiiRemoteAndNunchuk);

        let mut menu = OptionsMenu::new(kart.clone(), &ctx);
        assert_eq!(menu.wii_controller(), Some(WiiController::ClassicController));
        let i = at(&menu, Item::Controller).unwrap();
        assert!(matches!(menu.choose(i, &mut ctx), Transition::None));
        assert_eq!(stored(&ctx, kart), WiiController::WiiRemoteAndNunchuk);
    }

    #[test]
    fn the_panel_ends_above_the_hint_bar_with_any_number_of_rows() {
        for at_desk in [false, true] {
            for (rows, row_h) in [(4, PICK_H), (8, ITEM_H), (9, ITEM_H), (5, 108.0)] {
                let (panel, got) = panel_for(rows, row_h, at_desk);
                assert!(panel.y + panel.h < desk::hints_top(), "{rows} rows");
                assert!(got > 60.0 && got <= row_h, "{rows} rows of {got}");
            }
        }
    }

    /// A Games Root whose `switch/` holds `files`, in title order, with made-up keys when `keys`.
    fn switch_world(files: &[(&str, Vec<u8>)], keys: bool) -> (tempfile::TempDir, Ctx, Vec<GameRow>) {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = Ctx::empty();
        ctx.games_root = dir.path().join("Games");
        let found: Vec<_> = files
            .iter()
            .map(|(name, bytes)| {
                let rel_path = format!("switch/{name}");
                saves::write(&ctx.games_root.join(&rel_path), bytes).unwrap();
                FoundGame {
                    system: "switch",
                    title: (*name).into(),
                    rel_path,
                }
            })
            .collect();
        if keys {
            let bios = cores::SWITCH_KEYS.dir(&ctx.games_root);
            fs::create_dir_all(&bios).unwrap();
            switch_saves::tests::good_keys(&bios);
        }
        ctx.library.sync_system("switch", &found, 0).unwrap();
        let games = ctx.library.system_games("switch", SortOrder::AZ).unwrap();
        (dir, ctx, games)
    }

    #[test]
    fn a_switch_games_save_data_is_its_own_folders_in_the_nand() {
        use switch_saves::tests::nsp;
        let (one, two) = (0x0100_ABCD_0001_0000, 0x0100_ABCD_0002_0000);
        let (_dir, mut ctx, games) = switch_world(&[("One.nsp", nsp(one)), ("Two.nsp", nsp(two))], true);
        let nand = ctx
            .games_root
            .join("saves/switch/suyu/nand/user/save/0000000000000000");
        let save = |user: &str, id: u64| nand.join(user).join(format!("{id:016X}")).join("slot/save.dat");
        // suyu makes a Game's folder when it starts, before it ever saves.
        fs::create_dir_all(save("A", one).parent().unwrap()).unwrap();
        let menu = OptionsMenu::new(games[0].clone(), &ctx);
        assert!(!menu.enabled(Item::DeleteSaveData), "an empty folder is no save");
        assert_eq!(menu.item_note(Item::DeleteSaveData), None);

        for (user, id) in [("A", one), ("B", one), ("A", two)] {
            saves::write(&save(user, id), b"save").unwrap();
        }
        let mut menu = OptionsMenu::new(games[0].clone(), &ctx);
        open_delete(&mut menu, &mut ctx);
        assert_eq!(pickable_rows(&menu), [false, false, true, true]);
        let body = menu.delete_body(SaveData::InGameSave);
        assert!(
            body.contains("every user") && body.contains("an update"),
            "{body}"
        );
        assert!(!menu.delete_body(SaveData::Everything).contains("Resume State"));
        let (title, next) = answer(&mut menu, &mut ctx, true);
        assert_eq!(title, "Delete the In-game Save?");
        assert!(matches!(next, Transition::None), "no error");
        assert!(!save("A", one).exists() && !save("B", one).exists());
        assert!(!nand.join("A").join(format!("{one:016X}")).exists());
        assert!(save("A", two).exists(), "another Game's save stays");
        assert!(nand.join("B").is_dir(), "and so does the user");
        assert!(!menu.enabled(Item::DeleteSaveData), "nothing is left");
    }

    #[test]
    fn a_switch_game_doesnt_share_its_save_with_one_of_the_same_file_name() {
        use switch_saves::tests::nsp;
        let id = 0x0100_ABCD_0001_0000;
        let (_dir, ctx, games) = switch_world(&[("G.nsp", nsp(id)), ("G.nro", b"x".to_vec())], true);
        for game in games {
            assert!(OptionsMenu::new(game, &ctx).same_stem.is_empty());
        }
    }

    #[test]
    fn a_switch_game_whose_save_cant_be_told_apart_says_why() {
        use switch_saves::tests::nsp;
        let id = 0x0100_ABCD_0001_0000;
        let note = |file: &str, bytes: Vec<u8>, keys: bool| {
            let (_dir, ctx, games) = switch_world(&[(file, bytes)], keys);
            let menu = OptionsMenu::new(games[0].clone(), &ctx);
            assert!(!menu.enabled(Item::DeleteSaveData), "{file}");
            menu.item_note(Item::DeleteSaveData)
        };
        assert_eq!(
            note("G.nro", b"x".to_vec(), true).as_deref(),
            Some("On the emulated SD card")
        );
        assert_eq!(
            note("G.nsp", nsp(id), false).as_deref(),
            Some("Needs your prod.keys")
        );
        assert_eq!(
            note("G.nsp", b"x".to_vec(), true).as_deref(),
            Some("Save not identified")
        );
        assert_eq!(note("G.nsp", nsp(id), true), None, "it can, and has never saved");
    }
}
