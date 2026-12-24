# Panthalassa Requirements

Requirements for v1, plus the speedrun timer (FR-RUN), which follows v1 in milestone 7. Terms follow [CONTEXT.md](../CONTEXT.md). Decisions behind them are in [adr/](adr/). IDs are referenced from [user-stories.md](user-stories.md).

## Systems

The table is in **System Order**: Nintendo first, then Sony, each by European release date. This order is used everywhere Systems are listed (see FR-CAR-8). PS2, 3DS, GameCube and Wii became Embedded in milestone 8 (ADR 0016); before, they were External in PCSX2, Azahar and Dolphin.

| System | Folder | Year (EU) | Kind | Played with |
|---|---|---|---|---|
| NES | `nes` | 1986 | Embedded | Mesen core |
| Game Boy | `gb` | 1990 | Embedded | SameBoy core |
| SNES | `snes` | 1992 | Embedded | bsnes core |
| Nintendo 64 | `n64` | 1997 | Embedded | Mupen64Plus-Next core |
| Game Boy Color | `gbc` | 1998 | Embedded | SameBoy core |
| Game Boy Advance | `gba` | 2001 | Embedded | mGBA core |
| GameCube | `gc` | 2002 | Embedded | Dolphin core |
| Nintendo DS | `nds` | 2005 | Embedded | melonDS DS core |
| Wii | `wii` | 2006 | Embedded | Dolphin core |
| 3DS | `3ds` | 2011 | Embedded | Azahar core |
| Wii U | `wiiu` | 2012 | External | Cemu |
| Switch | `switch` | 2017 | Embedded | suyu Core (built from source, ADR 0019) |
| Switch 2 | `switch2` | 2025 | Upcoming | not playable yet |
| PlayStation | `ps1` | 1995 | Embedded | Beetle PSX HW core |
| PlayStation 2 | `ps2` | 2000 | Embedded | LRPS2 core |
| PSP | `psp` | 2005 | Embedded | PPSSPP core |
| PlayStation 3 | `ps3` | 2007 | External | RPCS3 |
| PlayStation 4 | `ps4` | 2013 | External | shadPS4 |
| PlayStation 5 | `ps5` | 2020 | Upcoming | not playable yet |

## Functional requirements

### Library

- **FR-LIB-1** Panthalassa scans the Games Root at startup. Each System folder is scanned only for that System.
- **FR-LIB-2** Panthalassa watches the Games Root while running. Added, removed and renamed Games appear without a restart.
- **FR-LIB-3** Settings offers a manual "Rescan library" action.
- **FR-LIB-4** In `ps3`, `ps4`, `ps5` and `wiiu`, each subfolder that contains the System's expected game structure counts as one Game. In `wiiu`, a single `.wua`, `.wud` or `.wux` file is also one Game. Elsewhere, each file with a recognised extension is one Game.
- **FR-LIB-5** Games installed inside a Standalone Emulator's own storage (e.g. RPCS3 `.pkg` installs, Azahar `.cia` installs) are not listed.
- **FR-LIB-6** The Display Title is derived from the file or folder name with region, revision and dump tags removed. For example, `Super Mario World (USA) [!].sfc` becomes "Super Mario World". A release year in parentheses stays, so `The Legend of Zelda - Ocarina of Time (2026).nup` keeps its "(2026)", and the `.nkit` of a `.nkit.iso` is dropped.
- **FR-LIB-7** Panthalassa records, per Game: date added, last played, Playtime, Favorite flag, Hidden flag, renamed title, chosen Artwork, release date, and for a Wii Game its controller.
- **FR-LIB-8** Playtime for External Systems is measured as the Standalone Emulator process's running time.
- **FR-LIB-9** BIOS files live in `<Games Root>/bios/`, In-game Saves in `<Games Root>/saves/<system>/`, and Save States and Resume States in `<Games Root>/states/<system>/`.

### Home and Shelves

- **FR-HOME-1** Panthalassa opens on Home.
- **FR-HOME-2** Home shows the Shelves the player has switched on, in the order the player gave them. Settings → Home lists the four Shelves (Favorites, Continue playing, Recently added, Most played) in Home's order: Confirm switches the focused Shelf on or off, and left/right move it up or down the list. By default all four are on, in that order. The last Shelf left on can't be switched off.
- **FR-HOME-3** Each Shelf shows at most 20 Games. A "See all" item opens a grid of every Game in the library in that Shelf's order (Last played, Recently added or Most played), with Games never played last; on Favorites it opens a grid of the Favorites only. That grid can be sorted like a Console Page (FR-CAR-5), but the order chosen there is not remembered: it opens in its Shelf's order every time. The "See all" item of Continue playing, Recently added and Most played reads "All games" with the number of Games it opens; on Favorites it reads "See all" with the number of Favorites. On a Shelf, a press of Left on its first Game moves to its last item (its "See all" or "All games" item) and a press of Right on that item moves to its first Game; while Left or Right is held, the focus stops at either end. The Sort button (X on a Nintendo-style controller) opens the same grid from any Game of the Shelf.
- **FR-HOME-4** Recently added holds the 20 most recently found Games. Continue playing is ordered by last played. Most played is ordered by Playtime.
- **FR-HOME-5** An empty Shelf stays visible, and Home shows a hint explaining how to fill it. With no Games at all (hidden ones included), Home says instead that each System has its folder in the Games Root, with a button that looks for Games again and one that shows the folders in the file manager.
- **FR-HOME-6** At most 5 Favorites exist. Favoriting a 6th Game opens a picker to choose which Favorite to replace.
- **FR-HOME-7** Home shows one Shelf at a time: its chosen Game large, the Games beside it smaller, and the names of all the Shelves, of which the shown one is highlighted. A box shows the chosen Game's Display Title, System, Playtime and when it was last played. Up and Down, a mouse wheel notch or a click on a name go to another Shelf, which shows the Game it was left on. While this moves, the next input is taken at once.
- **FR-HOME-8** While Favorites and Continue playing are both empty, Home opens on the first Shelf shown that has Games (normally Recently added), so a new player sees their Games at once; with only hidden Games it opens on the first Shelf. A sideways wheel or touchpad swipe goes along the Shelf and stops at its ends. A click on a Game that isn't chosen chooses it, and a click on the chosen one opens it.

### Carousel and Console Pages

- **FR-CAR-1** L1/R1, or clicking a tab, switches between Home and Carousel.
- **FR-CAR-2** The Carousel always lists all 19 Systems in System Order, whatever was picked in First-run Setup. Each System has an islet of its own in a ring in the sea, in the System's colour and with something prehistoric on it; the shark stands on the chosen one's and jumps when another is chosen. The screen shows the chosen System's name, maker, European release year and number of Games, the names of its two neighbours, and a bar with a square in every System's colour. Clicking an islet or a square goes there, clicking the chosen one opens it. There are no maker labels or dividers. B goes to Home. A wheel or touchpad moves the Carousel one System per notch, however the swipe is split into events.
- **FR-CAR-3** Selecting a System opens its Console Page: its Games as a row of covers on the System's islet, headed by the System's name, the number of Games, maker and year. The row works like a Shelf: a press goes round its ends, a held direction stops there. X opens all of them in a grid of tall covers, and does so from the Carousel too.
- **FR-CAR-4** A System with no Games keeps its place in the Carousel, but the thing on its islet and its square in the bar are pale. Its Console Page explains which folder to put files in.
- **FR-CAR-5** A Console Page's Games can be sorted, in its grid, A–Z, Z–A, by Last played, by Most played, by Recently added, by Newest release or by Oldest release; the Sort button (or a click on the sort chip) opens a list of the seven, with the current one focused; picking one sorts the grid and moves the focus to its first Game. The two release orders use the Game's release date (FR-ART-5): a Game without one comes last in both, A–Z among themselves. The sort order is global: changing it on one Console Page applies to all of them until it is changed again. It persists across restarts.
- **FR-CAR-6** The Carousel opens on the System last viewed, across restarts. On the very first launch it opens on NES.
- **FR-CAR-7** The Carousel wraps around in both directions. Holding left or right speeds up scrolling, to at most 12 Systems a second. When the player goes on faster than the shark can jump, it flies along the ring until they stop. There is no shortcut to jump between makers.
- **FR-CAR-8** System Order is defined once and used everywhere Systems are listed: the Carousel, the First-run Setup checklist, Settings → BIOS status, and the README.
- **FR-CAR-9** When an External System's Standalone Emulator isn't installed:
  - The Carousel says so on yellow when the System is chosen, and its name tag beside a neighbour is yellow with a warning.
  - Its Console Page names the missing emulator and leads to its grid, which shows a notice at the top with the `flatpak install` command, a copy button, and a **Check again** button that clears the notice without a restart once the emulator is found.
  - Browsing, Artwork and the Options Menu still work. Play is disabled until the emulator is installed.
  - On the Details Page, Play is greyed out, focus starts on Options, and a line says which emulator is missing and that the install command is on the System's Console Page.
  - If the System also has no Games, the notice appears above the empty-library message.
- **FR-CAR-10** Embedded Systems never show the missing-emulator notice, because their Core downloads on first Play. If that download fails (e.g. offline), pressing Play shows a clear error.

### Details and Options

- **FR-DET-1** Selecting a Game opens its Details Page. Pressing confirm on Play launches it; for an Upcoming System (Switch 2, PS5) it shows a "Not playable yet" message instead and starts nothing.
- **FR-DET-2** The Details Page shows the Game's cover on the handheld next to the shark, plus System, what runs the Game (its Core or emulator), Playtime, last played, date added, release year (when known), Favorite status, number of Save States (embedded only), file name and size.
- **FR-DET-3** The Options Menu opens with Y or right-click on any highlighted Game (Shelves, grids, search results) and from the Details Page.
- **FR-DET-4** Options Menu actions: add or remove Favorite, load Save State (with slot picker, embedded only), start from power-on (embedded only), delete save data: Resume State, Save States, In-game Save, or everything (embedded only), choose different Artwork, rename Display Title, hide Game, show file in the file manager; for a Wii Game, its Controller: Wii Remote and Nunchuk (the default) or Classic Controller (FR-NEW-3).
- **FR-DET-5** Renaming never changes the file on disk.
- **FR-DET-6** Hidden Games appear in no view except Settings → Hidden games, where they can be unhidden.

### Artwork

- **FR-ART-1** Panthalassa fetches tall covers from SteamGridDB, matching the title cleaned from the file or folder name (FR-LIB-6) and taking the top result automatically. Renaming a Game changes only its Display Title, never which Artwork it gets; a new file name searches again.
- **FR-ART-2** "Choose artwork" lets the player browse other SteamGridDB covers for that Game.
- **FR-ART-3** Without an API key, or without a match, Panthalassa draws a cover in the System's colour with the Display Title on it.
- **FR-ART-4** Fetched Artwork is cached locally and not re-downloaded on every start.
- **FR-ART-5** A Game's release date is the one SteamGridDB gives for the game its title matched (FR-ART-1). When the player sorts a grid by Newest release or Oldest release, Panthalassa asks SteamGridDB once for each Game in that grid whose date it has not asked for yet, in the background and without fetching images; it never asks about the whole library on its own (SteamGridDB's terms forbid bulk use). Without an API key or without a match, a Game has no release date. A grid sorted by a release order says why its Games are not in date order: without an API key, "Release dates need a SteamGridDB API key (Settings → Artwork)"; with a key but SteamGridDB's requests stopped this run (the key refused, or asked to slow down), "Release dates can't be fetched right now (SteamGridDB refused the requests)"; while dates are being asked for, "Getting release dates… n of N".

### Search

- **FR-SRCH-1** Search opens with Ctrl+F on the keyboard, L3 on a controller, or a clickable search icon.
- **FR-SRCH-2** A controller player types with an on-screen keyboard.
- **FR-SRCH-3** Results are a grid filtered live by Display Title across all Systems. Each result shows a System badge.

### Embedded play

- **FR-EMB-1** Panthalassa loads Cores and supports libretro OpenGL hardware rendering, so every Embedded System runs inside it: nine in v1, thirteen from milestone 8.
- **FR-EMB-2** Panthalassa downloads each Core from the libretro build server the first time it is needed and stores it under `~/.local/share/panthalassa/cores/`.
- **FR-EMB-3** The Pause Menu opens with the Guide button, with Select+Start, or with Esc.
- **FR-EMB-4** The Pause Menu offers: resume, save to slot, load from slot, restart, and quit to library.
- **FR-EMB-5** Each Game has 3 manual Save State slots. Each slot shows a screenshot and a timestamp.
- **FR-EMB-6** Quitting an embedded Game writes a Resume State. The next launch of that Game continues from it, unless the player chose Start from power-on.
- **FR-EMB-7** In-game Saves are always written to disk, regardless of Save States.
- **FR-EMB-8** 2–4 controllers are supported. Player order follows connection order.
- **FR-EMB-9** A fixed default keyboard layout allows playing without a controller.
- **FR-EMB-10** In-game buttons map by position to the original console's controller. The exception: on PS1, PS2 and PSP, a controller with Nintendo letters on its face buttons (Switch Pro Controller, Joy-Con pair, or a single Joy-Con held sideways: A on the right, B at the bottom) maps them by letter, A to ✕, B to ○, X to □ and Y to △, so its A confirms as on an Xbox controller. Its other buttons, and every other controller, still map by position.
- **FR-EMB-11** There is no fast-forward.
- **FR-EMB-12** If a required BIOS is missing, Panthalassa says which file to place in which folder instead of failing silently.
- **FR-EMB-13** N64 Games are cropped to their picture: European (PAL) ones without the PAL frame's black borders, and every N64 Game without the black border it draws around its own picture, found automatically (ADR 0021).
- **FR-EMB-14** When a Core reports why it couldn't start or run a Game (a missing BIOS, an encrypted dump), Panthalassa shows that reason instead of only saying the Game couldn't start.
- **FR-EMB-15** Cores that keep their own In-game Saves (memory cards, NAND, SD card files) write them under `<Games Root>/saves/<system>/`. Delete save data removes a Game's own save file where the Core keeps one per Game, or its own folders where the Core keeps them per Game (Switch, FR-NEW-5), and otherwise says the In-game Save is kept by the Core.

### PS2, 3DS, GameCube and Wii

Built in milestone 8 (ADR 0016, research in [research/m8-newer-cores.md](research/m8-newer-cores.md)).

- **FR-NEW-1** PS2 Games run with the LRPS2 Core, rendering with OpenGL. It needs the player's PS2 BIOS dump, any file name, in `<Games Root>/bios/pcsx2/bios/`; without one, Panthalassa says so and names that folder (FR-EMB-12). Each Game gets its own memory card.
- **FR-NEW-2** 3DS Games run with the Azahar Core, rendering with OpenGL: homebrew and decrypted Games. How the two screens are shown is a choice in Settings → Display, with the same three layouts as DS (FR-DS-1): Large and small (the default, laid out as on DS), Side by side, or One screen. R3 (Tab on the keyboard) swaps the screens, as on DS, and the touch screen takes the mouse and a right-stick cursor, which L3 taps with, as on DS (FR-DS-3). An encrypted dump gets a message saying it must be decrypted.
- **FR-NEW-3** GameCube and Wii Games run with the Dolphin Core, rendering with OpenGL. Panthalassa downloads Dolphin's system files with the Core. On Wii, the controller stands in for a Wii Remote with a Nunchuk or, for a Game set to it in its Options Menu (FR-DET-4), a Classic Controller; the choice is kept per Game and applies from the Game's next start.
- **FR-NEW-4** These Systems also take homebrew in the form their Cores load directly: `.elf` for PS2, `.3dsx` for 3DS, `.dol` and `.elf` for GameCube and Wii.
- **FR-NEW-5** Switch Games run with the swigino Core (ADR 0019, ADR 0022), Panthalassa's own fork of suyu's libretro Core in `swigino/`. Panthalassa downloads it like every other Core, from a release Panthalassa's GitHub Actions build and publish, pinned by its SHA-256; a download that doesn't match isn't installed. `scripts/build-swigino-core.sh` builds the same Core locally. Encrypted Games (`.nsp`, `.xci`) need the player's own `prod.keys` in `<Games Root>/bios/switch/`, copied to the Core before each start; without them, Panthalassa says so and names that folder. Homebrew (`.nro`) needs none. The Core has no Save States and no Resume State: the Pause Menu shows Save state and Load state greyed with a note, and the Options Menu and Details Page leave them out. Restart shuts the Core down and loads it again for the same Game (ADR 0023). In-game Saves go in `<Games Root>/saves/switch/`. Delete save data removes the Game's folders in the Core's NAND, one per user, found by the application ID in the Game file, which takes the player's `prod.keys`; without them it is greyed and says so. Homebrew keeps its files on the emulated SD card, so for it Delete save data is greyed and says that.

### Nintendo DS

- **FR-DS-1** How DS shows its two screens is a choice in Settings → Display, one of three layouts: Large and small (the default), one large screen and one small screen beside it at the bottom right: the large screen fills the display's height and the small one the width left over, so the large one is three times the small one on a 16:9 display and five times on 16:10; it is never less than three times nor more than six times the small one, and where that limit applies the pair fills the width or the height instead (ADR 0020); Side by side, both screens next to each other at the same size; or One screen, the top screen alone, filling the display. The choice applies from the next Game started.
- **FR-DS-2** R3 (Tab on the keyboard) swaps the screens in every layout: which one is large, which one is on the left, or which one is shown.
- **FR-DS-3** The touch screen accepts mouse clicks, and a right-stick cursor that L3 taps with. Holding R2 blows into the microphone.
- **FR-DS-4** The DS's own BIOS and firmware are optional: with `bios7.bin`, `bios9.bin` and `firmware.bin` all in `<Games Root>/bios/`, at the sizes melonDS DS takes, DS Games run with them; otherwise with the Core's built-in ones. Play never asks for them; Settings → BIOS shows them as optional and names the missing ones.

### External play

- **FR-EXT-1** Panthalassa starts the System's Standalone Emulator with the Game, fullscreen where the emulator supports it.
- **FR-EXT-2** Panthalassa stays open in the background and becomes active again when the emulator exits.
- **FR-EXT-3** Players quit External Systems with the emulator's own controls. Panthalassa provides no kill combo.
- **FR-EXT-4** Standalone Emulators for Embedded Systems (Mesen, bsnes, SameBoy, mGBA, melonDS, RMG, PPSSPP, DuckStation, ares, and from milestone 8 PCSX2, Azahar and Dolphin), and Eden, stay installed but are never used or shown by Panthalassa.

### Controls and window

- **FR-UI-1** Every screen is fully usable with a controller alone, and with mouse and keyboard alone. With a keyboard, Page Up and Page Down move a grid by one screen of rows and Home and End to its first and last Game; Shift+Tab switches to the previous view. In Settings, the ‹ and › of a choice row step it back and forward with one click.
- **FR-UI-2** Menus use Nintendo-style confirm/back by default (right face button confirms). Settings can switch to Xbox/PlayStation style.
- **FR-UI-3** Startup window mode setting: Remember last (default), Always fullscreen, Always windowed.
- **FR-UI-4** The menus look different by day and in the evening, which lasts from 19:00 to 7:00 by the computer's clock. Settings → Display → Day and evening can fix either one.
- **FR-UI-5** Panthalassa does not start automatically on login.
- **FR-UI-6** The menus fill a screen taller than 16:9, such as a 16:10 laptop screen: they are laid out
  1920 wide and as tall as the screen's shape needs (up to 4:3), with nothing stretched. The extra
  height goes to the lists and grids, and whatever sits at the bottom (the hint bar, Setup's buttons)
  stays at the bottom. The Pause Menu and anything else shown over a running Game are laid out the same
  way. The Game's picture itself, in its own aspect ratio, fills the whole screen's height or its whole
  width, on a screen of any shape (ADR 0020). Menus on a screen wider than 16:9 show bars at the sides.
- **FR-UI-7** Every grid of covers (Console Pages, "See all", Search results) shows the same number of
  Games per row, which the player sets from 5 to 8 (default 6) in Settings → Display. The grid takes
  the left of the screen, beside the shark, whose handheld shows the chosen Game: the gaps between
  covers stay the same, and the covers grow or shrink to fit.
- **FR-UI-8** Beside a grid, a box shows the chosen Game's Display Title, its System and, on Console Pages
  and "See all", its Playtime, but not for a Game played for less than a minute. Settings → Display →
  Show Playtime (on by default) can leave the Playtime out there. Home's box always shows it.
- **FR-UI-9** The menus take place in one scene: a red shark on an island in a prehistoric sea, whose
  handheld shows what is chosen, a Game's cover or a picture for a setting. It is drawn beside the menus
  with OpenGL (ADR 0025); without OpenGL the menus have the Minimal design (FR-UI-13).
- **FR-UI-10** Panthalassa starts with an opening of 3.8 seconds that shows its name and who made it. Any key,
  button or click skips it and does nothing else. It doesn't play after First-run Setup or without OpenGL.
- **FR-UI-11** Starting an embedded Game throws the handheld at the player, and its screen opens onto the
  Game; Back stops this, any other press makes it faster. Pausing shrinks the Game's picture onto the
  handheld, and resuming brings it back before the Game and its sound go on.
- **FR-UI-12** Settings → Display → Motion can be set to Reduced. Then nothing fades, slides or jumps, the
  opening doesn't play, and starting and pausing a Game show still pictures. No animation ever makes the
  player wait before the next press counts.
- **FR-UI-13** Settings → Display → Design can be set to Minimal. Then there is no scene and no opening:
  covers and Systems lie flat on a plain background, by day or in the evening, and glide to their places.
  Every page has the same content and controls as in the full design, and the choice is kept.

### Settings

- **FR-SET-1** Settings contains: SteamGridDB API key, Hidden games, Games Root location, Rescan library, Update/redownload Cores, Controller test, Reset Playtime and stats, BIOS status per System, Startup window mode, DS and 3DS screen layout, Menu button style, Home Shelves (which are shown, and their order), Games per row, Show Playtime, Motion, Day and evening, About.

### Setup and configuration

- **FR-CFG-1** If the Config exists, Panthalassa starts directly on Home. If it does not exist, First-run Setup is shown.
- **FR-CFG-2** The owner's Config is written by hand outside the repo and fully describes their installed emulators and paths.
- **FR-CFG-3** The SteamGridDB API key is stored in `~/.config/panthalassa/secrets.toml`, never in the repo, and can be entered or changed in Settings at any time.
- **FR-CFG-4** First-run Setup flow:
  1. Pick Systems.
  2. Show the chosen emulator for each External System (no alternatives).
  3. Show one copyable `flatpak install` command that leaves out emulators already installed.
  4. Create the System folders.
  5. Download Cores for the chosen Embedded Systems.
  6. Optionally enter the API key.

### Speedrun timer

Built in milestone 7, after v1.

- **FR-RUN-1** The Details Page has a Speedrun action next to Play. It opens the Game's Speedrun Page, which lists the Game's Categories, each with its Personal Best and attempt count. From there the player starts a Run, edits Splits, adds, renames or deletes a Category, and views Run history.
- **FR-RUN-2** A Category is a named, ordered list of Splits (e.g. "Any%"). A Game can have any number of Categories. The Splits editor adds, renames, reorders and removes Splits. A controller player types names with the on-screen keyboard (FR-SRCH-2). Editing Splits never discards finished Runs, and a new Split has no times until a Run records one.
- **FR-RUN-3** Each Category is a LiveSplit `.lss` file in `<Games Root>/splits/<system>/<Game>/`, where `<Game>` is the Game's path inside its System folder, without the file extension. A `.lss` file placed there appears as a Category without a restart, and the files Panthalassa writes open in LiveSplit and LiveSplit One. Panthalassa uses only real time, but keeps game times and any other LiveSplit data when it rewrites a file.
- **FR-RUN-4** Timing is real time, shown to hundredths of a second. The first press of Split starts the timer, each further press records the current Split, and the press on the last Split finishes the Run. The timer keeps running while the Pause Menu is open. Every Run whose timer started counts as an attempt.
- **FR-RUN-5** Split controls are Split, Undo split, Skip split and Reset. Reset stops the timer and sets it back to zero, ready for the next Run.
  - Keyboard: LiveSplit's defaults, Numpad 1 (Split), Numpad 8 (Undo), Numpad 2 (Skip) and Numpad 3 (Reset).
  - Controller: Split is the pad's Share/Capture button where it has one. Undo, Skip and Reset are in the Pause Menu.
  - Settings → Speedrun controls changes the keys and the controller Split button. During a Run, the controller Split button is not passed to an embedded game.
- **FR-RUN-6** The timer shows the Category's Splits, each with its time and its difference from the comparison: green when ahead, red when behind, gold for a new Best Segment. Below them are the running time, the Personal Best and the Sum of Best. The comparison can be switched between Personal Best and Sum of Best.
- **FR-RUN-7** When a Run finishes faster than the Personal Best, it becomes the new Personal Best. Any Segment faster than its Best Segment becomes the new Best Segment, even in a Run that is later reset.
- **FR-RUN-8** Run history lists every finished Run of a Category with its date and final time, newest first, with the Personal Best marked.
- **FR-RUN-9** Every Run, embedded or external, opens the Timer Window: a separate, resizable window showing the splits panel, whose position and size are remembered. It closes when the Run's Game stops. On Wayland it can't stay above a fullscreen game, so it suits a second screen or a windowed game.
- **FR-RUN-10** On an Embedded System, starting a Run boots the Game from power-on, skipping its Resume State. The splits panel is also drawn in Panthalassa's own window: beside the picture where the picture leaves room, otherwise over a corner. Keys pressed while the Timer Window has focus still reach the game. Runs count towards Playtime.
- **FR-RUN-11** During an embedded Run the Pause Menu also offers Undo split, Skip split, Reset, Restart run (Reset plus a reboot from power-on), and Hide or Show the in-game splits panel. The Timer Window stays open either way. Loading a Save State or quitting to the library during a Run resets it.
- **FR-RUN-12** In-game Saves written during an embedded Run go to `<Games Root>/saves/<system>/speedrun/` instead of the normal place, so a Run never overwrites normal progress. They are kept between Runs.
- **FR-RUN-13** On an External System, starting a Run starts the Standalone Emulator like Play, and Panthalassa's main window minimises as usual while the Timer Window stays open. The Run is reset if the emulator exits before the Run finishes.
- **FR-RUN-14** During an external Run, the controller Split button works while the emulator has focus. The emulator may react to that button too. Keyboard split keys work there only if the desktop's global shortcuts portal delivers them. If it doesn't, the Timer Window says that External Runs split with the controller.

## Non-functional requirements

- **NFR-1 Platform:** Linux x86_64 (developed on Arch, GNOME, Wayland). Other platforms are out of scope.
- **NFR-2 Stack:** Rust, SDL3, OpenGL.
- **NFR-3 Responsiveness:** Library navigation stays smooth with a library of thousands of Games. Artwork loads asynchronously and never blocks input.
- **NFR-4 Emulation timing:** Embedded games run at their native frame rate without audio crackle on the owner's machine.
- **NFR-5 Privacy:** No telemetry. Network access is limited to the libretro build server, Panthalassa's own GitHub releases (for the swigino Core, and the GitHub asset host they redirect to) and SteamGridDB.
- **NFR-6 Repo hygiene:** The public repo never contains game files, BIOS files, console keys, or API keys. `.gitignore` enforces this for the usual file types.
- **NFR-7 Distribution:** v1 is built from source with `cargo build --release`. The README documents this. Panthalassa is not distributed as a Flatpak.
- **NFR-8 License:** GPL-3.0-or-later, copyright Matei Novotny (ADR 0014). The full text is in `LICENSE`.

## Milestones

See [milestones.md](milestones.md) for the build order and what each milestone delivers.

## Open questions

- **melonDS DS core:** whether it is published on the libretro build server needs verifying in milestone 4.
- **Global split keys:** whether GNOME's global shortcuts portal delivers keyboard split keys to Panthalassa while a Standalone Emulator has focus needs verifying in milestone 7 (FR-RUN-14).
